//! The expressions whose type can come from where they go: list literals,
//! `[]`, anonymous objects and lambdas (spec chapters 3, 5 and 8).
//!
//! Entry points: `Checker::list`, `Checker::anonymous`, `Checker::lambda`,
//! and `Checker::cannot_infer_value` (E0046).
//!
//! These are where the expected type of bidirectional checking does its
//! work: `[]` has no element to look at, and `n => n * 2` does not say
//! what `n` is, so both take what the place they go to expects. When
//! nothing expects anything, there is nothing to infer from: E0046.

use bazz_syntax::ast::{Expression, LambdaBody, ObjectField, Parameter};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::lookup::plural;
use crate::types::{Type, TypeId};

use super::report::Place;
use super::{Checker, Frame};

impl Checker<'_> {
    /// `[a, b, c]` takes the type of its elements; `[]` the type it is
    /// expected to have (spec chapter 3, "How inference works").
    pub(crate) fn list(
        &mut self,
        items: &[Expression],
        expected: Option<TypeId>,
        span: Span,
    ) -> TypeId {
        let expected_element = expected
            .map(|ty| self.context.program.types.non_null(ty))
            .and_then(|ty| match self.get(ty) {
                Type::List(element) if self.get(element) != Type::Unknown => Some(element),
                _ => None,
            });
        let element = match expected_element {
            Some(element) => {
                for item in items {
                    let ty = self.expression(item, Some(element));
                    self.expect(ty, element, item, Place::Element);
                }
                element
            }
            None if items.is_empty() => {
                self.cannot_infer_value(span, "`[]`", "write the type: `var xs: List<Int> = []`");
                self.common.unknown
            }
            None => {
                let items: Vec<&Expression> = items.iter().collect();
                let help = "write the type: `var xs: List<String?> = [null, ...]`";
                self.common_type(&items, "this list", help)
            }
        };
        self.intern(Type::List(element))
    }

    /// The one type of several values with nothing else to say it: the
    /// elements of a list, the arms of a `switch`. It is the type of the
    /// first value, and every other must fit it; but Ints and Floats mixed
    /// make Floats, as `[1, 2.5]` is a `List<Float>`, since every Int
    /// converts to a Float (spec chapter 3).
    pub(crate) fn common_type(&mut self, values: &[&Expression], what: &str, help: &str) -> TypeId {
        let types: Vec<TypeId> = values
            .iter()
            .map(|value| self.expression(value, None))
            .collect();
        let first = types[0];
        if self.get(first) == Type::Null {
            self.cannot_infer_value(values[0].span, what, help);
            return self.common.unknown;
        }
        if self.no_value(first, values[0]) {
            return self.common.unknown;
        }
        let shapes: Vec<Type> = types.iter().map(|&ty| self.get(ty)).collect();
        if shapes
            .iter()
            .all(|shape| matches!(shape, Type::Int | Type::Float))
            && shapes.contains(&Type::Float)
        {
            return self.common.float;
        }
        for (&ty, value) in types.iter().zip(values).skip(1) {
            self.expect(ty, first, value, Place::Element);
        }
        first
    }

    /// E0046 for a value with nothing to say its type: `[]`, `null`.
    pub(crate) fn cannot_infer_value(&mut self, span: Span, what: &str, help: &str) {
        self.report(
            Diagnostic::error(
                "E0046",
                format!("the type of {what} cannot be inferred"),
                span,
                "nothing here says what type this is",
            )
            .with_help(help),
        );
    }

    /// `new { name = "Ana", age = 30 }`: a type with these fields, in this
    /// order (spec chapter 8).
    pub(crate) fn anonymous(&mut self, fields: &[ObjectField]) -> TypeId {
        let mut typed = Vec::new();
        for field in fields {
            let ty = self.expression(&field.value, None);
            let name = self.text(field.name).to_string();
            if self.get(ty) == Type::Null {
                self.cannot_infer_value(field.value.span, &format!("`{name}`"), "an anonymous object cannot hold a bare `null`; use a class with a nullable field");
            }
            self.no_value(ty, &field.value);
            typed.push((name, ty));
        }
        self.intern(Type::Anonymous(typed))
    }

    /// A lambda. Its parameters take their types from where it is used,
    /// when they are not written; its result from its body, when it is not
    /// written (spec chapter 5, "Lambdas").
    pub(crate) fn lambda(
        &mut self,
        parameters: &[Parameter],
        result: Option<&bazz_syntax::ast::Type>,
        throws: Option<Span>,
        body: &LambdaBody,
        expected: Option<TypeId>,
        span: Span,
    ) -> TypeId {
        self.lambdas.push(span);
        let ty = self.lambda_body(parameters, result, throws, body, expected, span);
        self.lambdas.pop();
        ty
    }

    /// The frame a lambda's body is checked in. Whether the lambda may
    /// throw (spec chapter 10, "Lambdas"): when it is marked `throws`,
    /// yes; when it goes where a function that does not throw is
    /// expected, no; anywhere else it throws exactly when its body does,
    /// which `threw` records.
    fn lambda_frame(
        &self,
        declared: Option<TypeId>,
        written: bool,
        throws: Option<Span>,
        expected: Option<&Type>,
    ) -> Frame {
        let expected_not_to_throw = matches!(expected, Some(Type::Function { throws: false, .. }));
        Frame {
            written,
            throws: throws.is_some(),
            infers_throws: throws.is_none() && !expected_not_to_throw,
            ..Frame::new("this lambda".into(), declared)
        }
    }

    fn lambda_body(
        &mut self,
        parameters: &[Parameter],
        result: Option<&bazz_syntax::ast::Type>,
        throws: Option<Span>,
        body: &LambdaBody,
        expected: Option<TypeId>,
        span: Span,
    ) -> TypeId {
        let expected = expected.map(|ty| self.context.program.types.non_null(ty));
        let expected_type = expected.map(|ty| self.get(ty));
        let (hints, expected_result) = match expected_type.clone() {
            Some(Type::Function {
                parameters: hints,
                result,
                ..
            }) if hints.len() == parameters.len() => {
                (hints.into_iter().map(Some).collect(), Some(result))
            }
            Some(Type::Function {
                parameters: hints, ..
            }) => {
                let (wanted, given) = (hints.len(), parameters.len());
                self.report(
                    Diagnostic::error(
                        "E0044",
                        format!(
                            "this lambda takes {given} parameter{}, but {wanted} {} expected here",
                            plural(given),
                            if wanted == 1 { "is" } else { "are" }
                        ),
                        span,
                        format!(
                            "a function with {wanted} parameter{} goes here",
                            plural(wanted)
                        ),
                    )
                    .with_help(format!("write {wanted} parameter{}", plural(wanted))),
                );
                // Nothing else about it can be checked against what was
                // expected, so its parameters stay unknown, quietly.
                let unknown = self.common.unknown;
                for parameter in parameters {
                    self.set_symbol_type(parameter.name, unknown);
                }
                let known = std::mem::take(&mut self.known);
                let frame = self.lambda_frame(None, true, throws, None);
                self.frames.push(frame);
                match body {
                    LambdaBody::Expression(body) => {
                        self.expression(body, None);
                    }
                    LambdaBody::Block(block) => self.block(block),
                }
                self.frames.pop();
                self.known = known;
                return unknown;
            }
            _ => (vec![None; parameters.len()], None),
        };
        let mut types = Vec::new();
        for (parameter, hint) in parameters.iter().zip(hints) {
            let hint = hint.filter(|&hint| self.get(hint) != Type::Unknown);
            let ty = match (&parameter.ty, hint) {
                (Some(written), _) => self.written(written),
                (None, Some(hint)) => hint,
                (None, None) => {
                    let name = self.text(parameter.name);
                    self.cannot_infer_value(
                        parameter.name,
                        &format!("`{name}`"),
                        &format!("write it: `({name}: Int) => ...`"),
                    );
                    self.common.unknown
                }
            };
            self.set_symbol_type(parameter.name, ty);
            types.push(ty);
        }
        let written = result.is_some();
        let declared = match result {
            Some(written) => {
                let written = self.written(written);
                Some(self.context.program.types.result(written))
            }
            None => expected_result.filter(|&ty| self.get(ty) != Type::Unknown),
        };
        // A check for null outside says nothing inside: the lambda may run
        // later, when the variable has changed.
        let known = std::mem::take(&mut self.known);
        let frame = self.lambda_frame(declared, written, throws, expected_type.as_ref());
        self.frames.push(frame);
        let result = match body {
            LambdaBody::Expression(body) => {
                let ty = self.expression(body, declared);
                match declared {
                    Some(declared) if self.get(declared) != Type::Nothing => {
                        self.expect(ty, declared, body, Place::Return);
                        declared
                    }
                    _ => ty,
                }
            }
            LambdaBody::Block(block) => {
                self.block(block);
                let returned = self.frames.last().and_then(|frame| frame.returned);
                declared.or(returned).unwrap_or(self.common.nothing)
            }
        };
        let frame = self.frames.pop().expect("the lambda's frame");
        self.known = known;
        self.intern(Type::Function {
            parameters: types,
            result,
            throws: frame.throws || frame.threw,
        })
    }
}
