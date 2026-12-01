//! Exceptions (spec chapter 10): `throw`, `try` with `catch` and
//! `finally`, the `try` expression, and the rule that says where code
//! that can throw may be.
//!
//! Entry points: `Checker::throw_statement`, `Checker::try_statement`,
//! `Checker::try_expression`, `Checker::call_throws` (every call) and
//! `Checker::throwing`, the rule itself.
//!
//! # The rule
//!
//! A function says in its signature that it can throw: `throws`. So
//! wherever an exception can come from a call, or from `throw`, something
//! must deal with it (E0071). It is dealt with when the code is:
//!
//! - inside a `try` block with a `catch (e: Error)`, which catches every
//!   exception;
//! - inside a `try` expression, which turns the exception into a value;
//! - in a function, constructor or lambda marked `throws`, or in the
//!   script, which pass it on to whoever called them.
//!
//! The checker keeps that as two counters in the frame of the function
//! being checked (`Frame::covered`, `Frame::throws`), so a lambda written
//! inside a `try` block is not covered by it: the lambda may run later,
//! long after the `try` ended.
//!
//! The library raises its own exceptions, such as `IndexError` for an
//! index outside a list, anywhere. They need no `throws`: if they did,
//! every function that reads a list would need one. They can still be
//! caught.

use bazz_syntax::ast::{Block, Catch, Expression, ExpressionKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::types::{Type, TypeId};

use super::calls::Callee;
use super::report::{a, Place};
use super::{Checker, Exit};

impl Checker<'_> {
    /// E0071: code at `span` can throw (`what`, such as "`Read(...)`", and
    /// why, `label`). Fine where something deals with the exception (see
    /// the top of this file); a lambda that may infer whether it throws
    /// learns here that it does. `code` is the text to suggest after a
    /// `try`, when it is short.
    pub(crate) fn throwing(&mut self, span: Span, what: &str, label: String, code: Option<&str>) {
        let Some(frame) = self.frames.last_mut() else {
            // A field's or a constant's initial value: no function to
            // throw out of.
            let help = format!(
                "an initial value cannot throw; set it in a constructor marked `throws`, or {}",
                result_hint(code)
            );
            self.report_throwing(span, what, label, help);
            return;
        };
        if frame.covered > 0 || frame.throws {
            return;
        }
        if frame.infers_throws {
            frame.threw = true;
            return;
        }
        let name = frame.name.clone();
        let mark = match name.as_str() {
            "this lambda" => {
                "mark the lambda `throws`, as in `(x: Int) Int throws => ...`, ".to_string()
            }
            _ if name.starts_with("the constructor of") => {
                "mark the constructor `new(...) throws`, ".to_string()
            }
            _ if name.starts_with("the getter of") || name.starts_with("the setter of") => {
                String::new()
            }
            _ => format!("mark `{name}` with `throws`, "),
        };
        let help = format!(
            "{mark}catch it with `try {{ ... }} catch (e: Error) {{ ... }}`, or {}",
            result_hint(code)
        );
        self.report_throwing(span, what, label, help);
    }

    fn report_throwing(&mut self, span: Span, what: &str, label: String, help: String) {
        self.report(
            Diagnostic::error(
                "E0071",
                format!("{what} can throw, and nothing here handles it"),
                span,
                label,
            )
            .with_help(help),
        );
    }

    /// Whether a call can throw, and the rule (E0071) when it can: the
    /// callee is marked `throws`, or is a library method such as `Map`
    /// given a function that can throw.
    pub(crate) fn call_throws(
        &mut self,
        callee: &Callee,
        written: &Expression,
        arguments: &[Expression],
        span: Span,
    ) {
        let name = self.short(written.span).unwrap_or("this").to_string();
        let given_throwing = callee.rethrows
            && arguments.iter().any(|argument| {
                let ty = self
                    .context
                    .program
                    .expression_types
                    .get(&(self.file, argument.span))
                    .copied();
                ty.is_some_and(|ty| self.is_throwing_function(ty))
            });
        let label = match (callee.throws, given_throwing) {
            (true, _) if callee.symbol.is_some() || callee.constructor.is_some() => {
                format!("`{}` is marked `throws`", callee.name)
            }
            (true, _) => format!("`{name}` is a function that can throw"),
            (false, true) => format!("the function given to `{}` can throw", callee.name),
            (false, false) => return,
        };
        // `base(...)` builds the object being constructed: if it throws,
        // the object is only half built, so nothing in the constructor may
        // catch it and go on. Only `throws` on the constructor will do.
        if matches!(written.kind, ExpressionKind::Base) {
            if self.frames.last().is_some_and(|frame| frame.throws) {
                return;
            }
            self.report(
                Diagnostic::error(
                    "E0071",
                    "`base(...)` can throw, and the constructor is not marked `throws`",
                    span,
                    label,
                )
                .with_help("mark the constructor `new(...) throws`; a half-built object cannot be caught and used"),
            );
            return;
        }
        let what = format!("`{name}(...)`");
        self.throwing(span, &what, label, self.short(span));
    }

    /// Is `ty` a function, or a nullable function, that can throw?
    pub(crate) fn is_throwing_function(&self, ty: TypeId) -> bool {
        let plain = self.context.program.types.non_null(ty);
        matches!(self.get(plain), Type::Function { throws: true, .. })
    }

    /// `throw value`, or `throw` alone inside a `catch` (E0072 elsewhere).
    pub(crate) fn throw_statement(&mut self, value: Option<&Expression>, span: Span) {
        match value {
            Some(value) => {
                let error = self.common.error;
                let found = self.expression(value, Some(error));
                self.expect(found, error, value, Place::Thrown);
            }
            None if self.frames.last().is_some_and(|frame| frame.catching > 0) => {}
            None => {
                self.report(
                    Diagnostic::error(
                        "E0072",
                        "`throw` alone is used outside a `catch` block",
                        span,
                        "there is no caught exception to throw again",
                    )
                    .with_help(
                        "throw an Error: `throw new Error(\"...\")`; `throw` alone works only inside `catch`",
                    ),
                );
                return;
            }
        }
        let label = match self.frames.last() {
            Some(frame) => format!("this throws out of {}", frame.name),
            None => "this throws".to_string(),
        };
        self.throwing(span, "`throw`", label, None);
    }

    /// `try { ... } catch (e: T) { ... } finally { ... }`.
    ///
    /// The block is covered when one `catch` takes every Error. Each
    /// `catch` must name an Error class (E0073) that an earlier one does
    /// not already catch (E0074). A `catch` or a `finally` may start after
    /// any statement of the block, so what is known about `null` there,
    /// and after the whole `try`, forgets everything the `try` assigns.
    pub(crate) fn try_statement(
        &mut self,
        body: &Block,
        catches: &[Catch],
        finally: Option<&Block>,
    ) {
        let types: Vec<Option<TypeId>> =
            catches.iter().map(|catch| self.catch_type(catch)).collect();
        self.unreachable_catches(catches, &types);
        let covers_all = types.contains(&Some(self.common.error));

        self.forget_assigned_in(body);
        for catch in catches {
            self.forget_assigned_in(&catch.body);
        }
        if let Some(finally) = finally {
            self.forget_assigned_in(finally);
        }
        let known = self.known.clone();

        self.in_frame(|frame| frame.covered += usize::from(covers_all));
        self.block(body);
        self.in_frame(|frame| frame.covered -= usize::from(covers_all));
        for (catch, ty) in catches.iter().zip(types) {
            self.known = known.clone();
            self.set_symbol_type(catch.name, ty.unwrap_or(self.common.unknown));
            self.in_frame(|frame| frame.catching += 1);
            self.block(&catch.body);
            self.in_frame(|frame| frame.catching -= 1);
        }
        if let Some(finally) = finally {
            self.known = known.clone();
            self.in_frame(|frame| frame.exits.push(Exit::Finally));
            self.block(finally);
            self.in_frame(|frame| {
                frame.exits.pop();
            });
        }
        self.known = known;
    }

    fn in_frame(&mut self, change: impl FnOnce(&mut super::Frame)) {
        if let Some(frame) = self.frames.last_mut() {
            change(frame);
        }
    }

    /// The type a `catch` catches: `Error` or one of its classes, the
    /// library's or your own, never nullable (E0073).
    fn catch_type(&mut self, catch: &Catch) -> Option<TypeId> {
        let ty = self.written(&catch.ty);
        match self.get(ty) {
            Type::Error | Type::BuiltinError(_) => Some(ty),
            Type::Class { symbol, .. } if self.context.program.is_error_class(symbol) => Some(ty),
            Type::Unknown => None,
            _ => {
                let shown = self.show(ty);
                self.report(
                    Diagnostic::error(
                        "E0073",
                        format!("`catch` names {}, which is not an Error", a(&shown)),
                        catch.ty.span,
                        "only an Error, or one of its classes, can be thrown",
                    )
                    .with_help("catch `Error`, or one of its classes, such as `IndexError`"),
                );
                None
            }
        }
    }

    /// E0074: a `catch` after one that already catches its type, or a
    /// base of it. The first `catch` that fits takes the exception, so the
    /// later one could never run.
    fn unreachable_catches(&mut self, catches: &[Catch], types: &[Option<TypeId>]) {
        for (position, catch) in catches.iter().enumerate() {
            let Some(ty) = types[position] else {
                continue;
            };
            let earlier = types[..position]
                .iter()
                .flatten()
                .copied()
                .find(|&earlier| self.fits(ty, earlier));
            if let Some(earlier) = earlier {
                let (shown, earlier) = (self.show(ty), self.show(earlier));
                let label = match shown == earlier {
                    true => format!("an earlier `catch` already takes every {shown}"),
                    false => format!("an earlier `catch ({earlier})` already takes every {shown}"),
                };
                self.report(
                    Diagnostic::error(
                        "E0074",
                        format!("this `catch` of {shown} can never run"),
                        catch.ty.span,
                        label,
                    )
                    .with_help("put the more specific `catch` first, or remove this one"),
                );
            }
        }
    }

    /// `try value`: the value of the expression, or the exception it
    /// threw, as a result. Its type, with `T` the type of `value`:
    ///
    /// - `(T, Error)`;
    /// - `(A, B, Error)` for a tuple `(A, B)`;
    /// - `Error` (an `Error?`) for a call that gives nothing;
    /// - the same result for a result: `(T, Error)` stays `(T, Error)`,
    ///   and its Error is the one returned or the one thrown, whichever
    ///   came.
    pub(crate) fn try_expression(
        &mut self,
        inner: &Expression,
        expected: Option<TypeId>,
    ) -> TypeId {
        let hint = expected.and_then(|expected| match self.get(expected) {
            Type::Tuple(mut elements) if self.context.program.types.is_result(expected) => {
                elements.pop();
                match elements.len() {
                    1 => Some(elements[0]),
                    _ => Some(self.intern(Type::Tuple(elements))),
                }
            }
            _ => None,
        });
        self.in_frame(|frame| frame.covered += 1);
        let ty = self.expression(inner, hint);
        self.in_frame(|frame| frame.covered -= 1);
        let error = self.common.error;
        match self.get(ty) {
            Type::Unknown => ty,
            Type::Nothing => self.common.maybe_error,
            Type::Null => {
                self.cannot_infer_value(
                    inner.span,
                    "`null`",
                    "`try` needs a value with a type; write the value you mean",
                );
                self.common.unknown
            }
            _ if self.context.program.types.is_result(ty) => ty,
            Type::Tuple(mut elements) => {
                elements.push(error);
                let tuple = self.intern(Type::Tuple(elements));
                self.context.program.types.result(tuple)
            }
            _ => {
                let pair = self.intern(Type::Tuple(vec![ty, error]));
                self.context.program.types.result(pair)
            }
        }
    }

    /// E0076: `return`, `break` and `continue` (`jumps_in_loop`), and
    /// `.Try()`, may not leave a `finally` block. A `finally` runs while
    /// something else is already leaving: a return, or an exception. A
    /// jump out of it would quietly drop that, so it is not allowed.
    pub(crate) fn leaves_finally(&mut self, span: Span, what: &str, jumps_in_loop: bool) {
        let Some(frame) = self.frames.last() else {
            return;
        };
        let leaves = match jumps_in_loop {
            // `break` and `continue` stay inside a loop that is itself
            // inside the `finally`.
            true => frame.exits.last() == Some(&Exit::Finally),
            false => frame.exits.contains(&Exit::Finally),
        };
        if leaves {
            self.report(
                Diagnostic::error(
                    "E0076",
                    format!("{what} cannot leave a `finally` block"),
                    span,
                    "this would jump out of the `finally`",
                )
                .with_help("a `finally` always runs to its end; move this out of the `finally`"),
            );
        }
    }
}

/// The help that suggests a `try` expression: `write `try Read(path)` to
/// get a (T, Error) result`.
fn result_hint(code: Option<&str>) -> String {
    match code {
        Some(code) => format!("write `try {code}` to get a result"),
        None => "use a `try` expression to get a result".to_string(),
    }
}
