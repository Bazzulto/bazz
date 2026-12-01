//! The `switch` expression (spec chapter 5, "switch"): its patterns, the
//! type of its value, and the enum values it leaves out.
//!
//! Entry point: `Checker::switch`.
//!
//! A pattern in v1 is a constant (`3`, `"yes"`, `MAX`), an enum value
//! (`Color.Red`) or `_`, which matches anything. Anything computed while
//! the program runs is E0066: a pattern is something the compiler can
//! read, so it can tell which values no arm matches. On an enum, an arm
//! for each value, or a `_`, is expected; one left out is warning W0011,
//! because that value would reach the end of the switch, which throws a
//! `SwitchError`.
//!
//! An open enum of the library (spec chapter 13, "Open and closed enums")
//! is different: a later version may add a value that no arm of today
//! names, so an arm for each value is not enough. A switch over one with
//! no `_` is error E0077, even when it names every value there is now.

use bazz_syntax::ast::{Expression, ExpressionKind, Pattern, SwitchArm};
use bazz_syntax::diagnostic::Diagnostic;

use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::report::{a, Place};
use super::Checker;

impl Checker<'_> {
    /// `subject switch { arms }`: the type of the value it gives.
    pub(crate) fn switch(
        &mut self,
        subject: &Expression,
        arms: &[SwitchArm],
        expected: Option<TypeId>,
    ) -> TypeId {
        let subject_type = self.expression(subject, None);
        let mut covered = Vec::new();
        let mut discard = false;
        for arm in arms {
            match &arm.pattern {
                Pattern::Discard(_) => discard = true,
                Pattern::Value(pattern) => {
                    if let Some(value) = self.pattern(pattern, subject_type) {
                        covered.push(value);
                    }
                }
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
        if let (false, Type::Enum(enumeration)) = (discard, self.get(subject_type)) {
            match self.context.program.class_info(enumeration) {
                Some(info) if info.is_open => self.open_without_discard(enumeration, subject),
                _ => self.missing_cases(enumeration, &covered, subject),
            }
        }
        result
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
        if value.is_none() && !self.compile_time(pattern) {
            let text = self.short(pattern.span).unwrap_or("this");
            self.report(
                Diagnostic::error(
                    "E0066",
                    format!("`{text}` cannot be a pattern"),
                    pattern.span,
                    "this is computed while the program runs",
                )
                .with_help("a pattern is a constant, an enum value such as `Color.Red`, or `_`; compare other values with `if`"),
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
