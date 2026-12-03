//! The `switch` expression and the `is` test (spec chapter 5, "switch"
//! and "Type patterns"): their patterns, the type of the value a switch
//! gives, and what its arms leave out.
//!
//! Entry points: `Checker::switch` and `Checker::is_test`.
//!
//! A pattern is a constant (`3`, `"yes"`, `MAX`, `null`), an enum value
//! (`Color.Red`), `_`, which matches anything, or a **type pattern**
//! (`Circle c`, `Circle`), which matches a value whose type, while the
//! program runs, is that type or derives from it. Anything else computed
//! while the program runs is E0066: a pattern is something the compiler
//! can read, so it can tell which values no arm matches.
//!
//! What the arms leave out:
//!
//! - on an enum, an arm for each value, or a `_`, is expected; one left
//!   out is warning W0011, because that value would reach the end of the
//!   switch, which throws a `SwitchError`. An open enum of the library
//!   (spec chapter 13) needs a `_` even then (E0077): a later version may
//!   add a value no arm of today names;
//! - a switch with a type pattern must match every value (E0084): Bazz
//!   has no closed class hierarchies, so a class derived later would slip
//!   through every arm, and nothing else would ever warn about it. A `_`,
//!   or an arm for the subject's own type, plus `null` when it is
//!   nullable, closes it.
//!
//! The arms are tried in order, so an arm whose values an earlier arm
//! without `when` already takes can never run: E0083.

use bazz_syntax::ast::{Expression, ExpressionKind, Pattern, SwitchArm};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::narrowing::Facts;
use super::report::{a, Place};
use super::Checker;

/// What the arms read so far match for certain: the arms without `when`.
#[derive(Default)]
struct Covered {
    /// The arm that matches every value that is not null, if any.
    everything: Option<Span>,
    /// The arm `null` or `_`, if any.
    null: Option<Span>,
    /// The type patterns, with their arms.
    types: Vec<(TypeId, Span)>,
}

impl Checker<'_> {
    /// `subject switch { arms }`: the type of the value it gives.
    pub(crate) fn switch(
        &mut self,
        subject: &Expression,
        arms: &[SwitchArm],
        expected: Option<TypeId>,
    ) -> TypeId {
        let subject_type = self.expression(subject, None);
        let nullable = matches!(self.get(subject_type), Type::Nullable(_) | Type::Null);
        let mut covered = Covered::default();
        let mut enum_values = Vec::new();
        let mut tests_types = false;
        for arm in arms {
            let guarded = arm.guard.is_some();
            let tested = self.tested_type(&arm.pattern);
            let span = pattern_span(&arm.pattern);
            match (&arm.pattern, tested) {
                (Pattern::Discard(_), _) => {
                    if let (Some(earlier), true) =
                        (covered.everything, covered.null.is_some() || !nullable)
                    {
                        self.unreachable_arm(span, earlier);
                    }
                    if !guarded {
                        covered.everything.get_or_insert(span);
                        covered.null.get_or_insert(span);
                    }
                }
                (_, Some(tested)) => {
                    tests_types = true;
                    self.type_pattern(&arm.pattern, tested, subject_type);
                    if let Some(earlier) = self.covering_arm(&covered, tested) {
                        self.unreachable_arm(span, earlier);
                    }
                    if !guarded {
                        covered.types.push((tested, span));
                        let inner = self.without_null(subject_type);
                        if self.subtype(inner, tested) {
                            covered.everything.get_or_insert(span);
                        }
                    }
                }
                (Pattern::Type { .. }, None) => unreachable!("`tested_type` gives a type"),
                (Pattern::Value(pattern), None) => {
                    let value = self.pattern(pattern, subject_type);
                    if matches!(pattern.kind, ExpressionKind::Null) {
                        if let Some(earlier) = covered.null {
                            self.unreachable_arm(span, earlier);
                        }
                        if !guarded {
                            covered.null.get_or_insert(span);
                        }
                    } else {
                        let ty = self.type_at(pattern.span);
                        if let Some(earlier) = self.covering_arm(&covered, ty) {
                            self.unreachable_arm(span, earlier);
                        }
                        if !guarded {
                            enum_values.extend(value);
                        }
                    }
                }
            }
            if let Some(guard) = &arm.guard {
                self.condition(guard);
            }
        }
        let values: Vec<&Expression> = arms.iter().map(|arm| &arm.value).collect();
        let result = match expected.filter(|&ty| self.get(ty) != Type::Unknown) {
            Some(expected) => {
                for value in &values {
                    let ty = self.expression(value, Some(expected));
                    self.expect(ty, expected, value, Place::Element);
                }
                expected
            }
            None => self.common_type(
                &values,
                "this switch",
                "write the type where the value goes, such as `var x: String? = ...`",
            ),
        };
        let complete = covered.everything.is_some() && (covered.null.is_some() || !nullable);
        if tests_types && !complete {
            self.not_covered(subject, subject_type, covered.everything.is_some());
        }
        if let (None, Type::Enum(enumeration)) = (covered.everything, self.get(subject_type)) {
            match self.context.program.class_info(enumeration) {
                Some(info) if info.is_open => self.open_without_discard(enumeration, subject),
                _ => self.missing_cases(enumeration, &enum_values, subject),
            }
        }
        result
    }

    /// `value is pattern`, a Bool, and what it tells when it is true and
    /// when it is false: a variable that matches a type or a constant
    /// other than `null` is not null (`narrowing`).
    pub(crate) fn is_test(&mut self, value: &Expression, pattern: &Pattern) -> (Facts, Facts) {
        let subject = self.expression(value, None);
        let tested = self.tested_type(pattern);
        let is_null = match (pattern, tested) {
            (_, Some(tested)) => {
                self.type_pattern(pattern, tested, subject);
                false
            }
            (Pattern::Value(constant), None) => {
                self.pattern(constant, subject);
                matches!(constant.kind, ExpressionKind::Null)
            }
            // The parser refuses `x is _` (E0050).
            _ => return (Vec::new(), Vec::new()),
        };
        self.is_facts(value, is_null)
    }

    /// The type a pattern tests, if it is a type pattern. A type the
    /// parser saw always has one, if only `Unknown` after a mistake.
    fn tested_type(&self, pattern: &Pattern) -> Option<TypeId> {
        let tested = self.context.program.pattern_type(self.file, pattern);
        match pattern {
            Pattern::Type { .. } => Some(tested.unwrap_or(self.common.unknown)),
            _ => tested,
        }
    }

    /// A type pattern: the type must be one a value of the subject's type
    /// can have while the program runs (E0082), and it has no `?` (E0086).
    /// Its binding, if any, is a variable of that type.
    fn type_pattern(&mut self, pattern: &Pattern, tested: TypeId, subject: TypeId) {
        let span = pattern_span(pattern);
        let binding = match pattern {
            Pattern::Type { binding, .. } => *binding,
            _ => None,
        };
        if let Type::Nullable(inner) = self.get(tested) {
            let shown = self.show(inner);
            self.report(
                Diagnostic::error(
                    "E0086",
                    format!("a type pattern cannot be nullable: `{shown}?`"),
                    span,
                    "`null` is never of any type, so this `?` changes nothing",
                )
                .with_help(format!(
                    "test `{shown}`, and match `null` in an arm of its own: `null => ...`"
                )),
            );
            if let Some(binding) = binding {
                self.set_symbol_type(binding, inner);
            }
            return;
        }
        if let Some(binding) = binding {
            self.set_symbol_type(binding, tested);
        }
        if !self.can_be(subject, tested) {
            let inner = self.without_null(subject);
            let (value, wanted) = (self.show(inner), self.show(tested));
            let help = match self.get(inner) {
                Type::Class { symbol, .. } if !self.context.program.is_struct(symbol) => format!(
                    "a type pattern tests what the value may be while the program runs: `{value}` itself, a class derived from it, or an interface"
                ),
                Type::Interface { .. } | Type::Error | Type::BuiltinError(_) => format!(
                    "a type pattern tests what the value may be while the program runs: `{value}` itself, a class derived from it, or an interface"
                ),
                _ => format!(
                    "nothing derives from `{value}`, so a value of it is never anything else; match it with a constant or `_`"
                ),
            };
            self.report(
                Diagnostic::error(
                    "E0082",
                    format!("{} is never {}", a(&value), a(&wanted)),
                    span,
                    "this pattern can never match",
                )
                .with_help(help),
            );
        }
    }

    /// Can a value of type `subject` be a `tested` while the program runs?
    /// Yes when one derives from the other, and when one is an interface
    /// and the other an interface or a class you can derive from: a class
    /// derived from it may implement the interface. A struct, a number, a
    /// String and the other built-in types have no derived classes.
    fn can_be(&mut self, subject: TypeId, tested: TypeId) -> bool {
        let subject = self.without_null(subject);
        // A mistake inside the type was reported already (`Box` without
        // its `<T>` is E0044).
        if let Type::Class { arguments, .. } | Type::Interface { arguments, .. } = self.get(tested)
        {
            if arguments
                .iter()
                .any(|&argument| self.get(argument) == Type::Unknown)
            {
                return true;
            }
        }
        if self.subtype(tested, subject) || self.subtype(subject, tested) {
            return true;
        }
        let program = &self.context.program;
        let open = |ty: &Type| match ty {
            Type::Interface { .. } | Type::Parameter(_) | Type::Error | Type::BuiltinError(_) => {
                true
            }
            Type::Class { symbol, .. } => program
                .class_info(*symbol)
                .is_some_and(|info| !info.is_struct),
            _ => false,
        };
        let (subject, tested) = (self.get(subject), self.get(tested));
        match (&subject, &tested) {
            (Type::Parameter(_), _) | (_, Type::Parameter(_)) => true,
            (Type::Interface { .. }, other) | (other, Type::Interface { .. }) => open(other),
            _ => false,
        }
    }

    /// Is every value of type `value` a `wanted`, with no conversion: an
    /// Int is never a Float while the program runs.
    pub(crate) fn subtype(&mut self, value: TypeId, wanted: TypeId) -> bool {
        self.fits_with(value, wanted, false)
    }

    pub(crate) fn without_null(&self, ty: TypeId) -> TypeId {
        match self.get(ty) {
            Type::Nullable(inner) => inner,
            _ => ty,
        }
    }

    fn type_at(&self, span: Span) -> TypeId {
        self.context
            .program
            .expression_types
            .get(&(self.file, span))
            .copied()
            .unwrap_or(self.common.unknown)
    }

    /// The earlier arm that already matches every value of type `ty`.
    fn covering_arm(&mut self, covered: &Covered, ty: TypeId) -> Option<Span> {
        if let Some(everything) = covered.everything {
            return Some(everything);
        }
        covered
            .types
            .iter()
            .find(|&&(earlier, _)| self.subtype(ty, earlier))
            .map(|&(_, span)| span)
    }

    /// E0083: an arm that an earlier one always takes first.
    fn unreachable_arm(&mut self, span: Span, earlier: Span) {
        let text = self.text(earlier);
        let line = earlier.start_position(&self.files[self.file].source).line;
        self.report(
            Diagnostic::error(
                "E0083",
                "this arm can never run",
                span,
                format!("`{text}` on line {line} matches every value this arm matches"),
            )
            .with_help(
                "the arms are tried in order: move this arm above the broader one, or remove it",
            ),
        );
    }

    /// E0084: a switch with a type pattern that some value gets through.
    fn not_covered(&mut self, subject: &Expression, ty: TypeId, everything: bool) {
        let shown = self.show(self.without_null(ty));
        let (message, help) = match everything {
            true => (
                "this switch leaves out `null`".to_string(),
                "add an arm for it: `null => ...`, or `_ => ...`".to_string(),
            ),
            false => (
                format!("this switch does not match every {shown}"),
                format!("add `_ => ...` as the last arm, or an arm for `{shown}` itself"),
            ),
        };
        self.report(
            Diagnostic::error(
                "E0084",
                message,
                subject.span,
                "a value no arm matches would throw a SwitchError here",
            )
            .with_help(help),
        );
    }

    /// Checks one pattern against the type of the subject. Returns the
    /// enum value it names, if it names one.
    fn pattern(&mut self, pattern: &Expression, subject: TypeId) -> Option<SymbolId> {
        let ty = self.expression(pattern, Some(subject));
        let name = match &pattern.kind {
            ExpressionKind::Member { name, .. } => Some(*name),
            ExpressionKind::Name => Some(pattern.span),
            _ => None,
        };
        let value = name
            .and_then(|name| self.symbol_at(name))
            .filter(|&symbol| {
                matches!(
                    self.context.program.symbol(symbol).kind,
                    SymbolKind::EnumValue
                )
            });
        let is_null = matches!(pattern.kind, ExpressionKind::Null);
        if value.is_none() && !is_null && !self.compile_time(pattern) {
            let text = self.short(pattern.span).unwrap_or("this");
            self.report(
                Diagnostic::error(
                    "E0066",
                    format!("`{text}` cannot be a pattern"),
                    pattern.span,
                    "this is computed while the program runs",
                )
                .with_help("a pattern is a constant, an enum value such as `Color.Red`, a type such as `Circle c`, or `_`; compare other values with `if`"),
            );
            return None;
        }
        if !self.fits(ty, subject) && !self.fits(subject, ty) {
            let (found, wanted) = (self.show(ty), self.show(subject));
            self.report(
                Diagnostic::error(
                    "E0043",
                    format!("{} is used where {} is expected", a(&found), a(&wanted)),
                    pattern.span,
                    format!("this pattern can never match {}", a(&wanted)),
                )
                .with_help(format!("match {} here", a(&wanted))),
            );
        }
        value
    }

    /// E0077: a switch over an open enum of the library with no `_`.
    fn open_without_discard(&mut self, enumeration: SymbolId, subject: &Expression) {
        let name = self.name_of(enumeration).to_string();
        self.report(
            Diagnostic::error(
                "E0077",
                format!("this switch on `{name}` needs a `_` arm"),
                subject.span,
                format!("`{name}` is open: a later version of the library may add values"),
            )
            .with_help(
                "add `_ => ...` for the values no arm names, those of today and those to come",
            ),
        );
    }

    /// W0011: the enum values no arm matches, when there is no `_`. The
    /// values are the enum's members, in the order they were declared.
    fn missing_cases(&mut self, enumeration: SymbolId, covered: &[SymbolId], subject: &Expression) {
        let program = &self.context.program;
        let Some(info) = program.class_info(enumeration) else {
            return;
        };
        let mut values: Vec<SymbolId> = info
            .members
            .values()
            .copied()
            .filter(|&member| matches!(program.symbol(member).kind, SymbolKind::EnumValue))
            .collect();
        values.sort();
        let name = self.name_of(enumeration).to_string();
        let missing: Vec<String> = values
            .into_iter()
            .filter(|value| !covered.contains(value))
            .map(|value| format!("`{name}.{}`", program.symbol(value).name))
            .collect();
        if missing.is_empty() {
            return;
        }
        let (last, rest) = missing.split_last().expect("one at least");
        let listed = match rest {
            [] => last.clone(),
            _ => format!("{} and {last}", rest.join(", ")),
        };
        self.report(
            Diagnostic::warning(
                "W0011",
                format!("this switch leaves out {listed}"),
                subject.span,
                format!("a {name} that no arm matches throws a SwitchError here"),
            )
            .with_help(format!(
                "add an arm for {}, or `_ => ...` for every other value",
                if missing.len() == 1 { "it" } else { "each" }
            )),
        );
    }
}

/// Where a pattern is, for its messages.
fn pattern_span(pattern: &Pattern) -> Span {
    match pattern {
        Pattern::Discard(span) => *span,
        Pattern::Value(value) => value.span,
        Pattern::Type { ty, binding } => binding.map_or(ty.span, |name| ty.span.merge(name)),
    }
}
