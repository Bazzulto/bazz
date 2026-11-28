//! Overloading: functions, methods and constructors that share a name and
//! differ in their parameters (spec chapter 4, "Overloading").
//!
//! Entry points: `Checker::callable` (what a function or method name
//! stands for: one callee, or all of its overloads), `Checker::choose`
//! (the overload a call means) and `Checker::same_parameters` (E0018 for
//! two overloads that cannot be told apart).
//!
//! # How a call picks its overload
//!
//! As in C#, in three steps:
//!
//! 1. Keep the overloads that take this many arguments.
//! 2. Keep those whose every parameter accepts its argument.
//! 3. Rank how each argument fits: *exactly* (the same type), or *with a
//!    conversion* (an Int where a Float is expected, a literal that takes
//!    a sized type, a `T` where a `T?` is, an object where its base class
//!    is). The best overload fits every argument at least as well as each
//!    other one, and one argument better. If there is none, the call is
//!    ambiguous (E0061); if step 1 or 2 leaves nothing, no overload fits
//!    (E0062).
//!
//! The arguments are typed once, before any overload is chosen, to see
//! what they are. That first look must not report anything: an argument
//! such as `[]` only has a type once its parameter is known. So its
//! diagnostics are dropped, and the chosen overload checks the arguments
//! again, the normal way, with the expected types.

use bazz_syntax::ast::{Expression, ExpressionKind, UnaryOperator};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::SymbolId;
use crate::types::{Type, TypeId};

use super::calls::{is_lambda, Callee};
use super::members::Member;
use super::relations::Bindings;
use super::Checker;

/// How well an argument fits its parameter.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Exact,
    Conversion,
}

impl Checker<'_> {
    /// A function or a method as a member: the one callee, or all its
    /// overloads, with the class's type arguments filled in from `map`.
    pub(crate) fn callable(&mut self, symbol: SymbolId, map: &Bindings) -> Member {
        let mut callees: Vec<Callee> = self
            .context
            .program
            .overloads_of(symbol)
            .into_iter()
            .map(|overload| self.callee_of(overload).substitute(self, map))
            .collect();
        match callees.len() {
            1 => Member::Method(callees.pop().expect("one callee")),
            _ => Member::Overloads(callees),
        }
    }

    /// The overload of `candidates` a call with `arguments` means, or
    /// `None` when none fits or several fit equally well (reported, and the
    /// arguments checked on their own).
    pub(crate) fn choose(
        &mut self,
        candidates: Vec<Callee>,
        arguments: &[Expression],
        span: Span,
    ) -> Option<Callee> {
        if candidates.len() == 1 {
            return candidates.into_iter().next();
        }
        let saved = self.context.diagnostics.len();
        let types: Vec<Option<TypeId>> = arguments
            .iter()
            .map(|argument| (!is_lambda(argument)).then(|| self.expression(argument, None)))
            .collect();
        self.context.diagnostics.truncate(saved);
        let mut ranked = Vec::new();
        for candidate in &candidates {
            let Some(parameters) = self.parameters_for(candidate, arguments.len()) else {
                continue;
            };
            let fits: Option<Vec<Fit>> = arguments
                .iter()
                .zip(&types)
                .zip(&parameters)
                .map(|((argument, &ty), &parameter)| {
                    self.fit(argument, ty, parameter, &candidate.type_parameters)
                })
                .collect();
            if let Some(fits) = fits {
                ranked.push((candidate, fits));
            }
        }
        let best = ranked.iter().position(|(_, fits)| {
            ranked
                .iter()
                .all(|(_, other)| std::ptr::eq(fits, other) || better(fits, other))
        });
        if let Some(best) = best {
            return Some(ranked[best].0.clone());
        }
        let shown: Vec<String> = types
            .iter()
            .map(|ty| ty.map_or("a lambda".to_string(), |ty| self.show(ty)))
            .collect();
        let tied: Vec<&Callee> = ranked.iter().map(|(candidate, _)| *candidate).collect();
        match tied.is_empty() {
            true => self.no_overload(&candidates, &shown, span),
            false => self.ambiguous_call(&tied, span),
        }
        for argument in arguments {
            self.expression(argument, None);
        }
        None
    }

    /// How `argument`, of type `ty` (`None` for a lambda), fits
    /// `parameter`; `None` when it does not.
    fn fit(
        &mut self,
        argument: &Expression,
        ty: Option<TypeId>,
        parameter: TypeId,
        variables: &[SymbolId],
    ) -> Option<Fit> {
        // TODO(check): a parameter of a generic overload, such as the `T`
        // of `F<T>(x: T)`, counts as a conversion for any argument, so a
        // generic overload never beats a plain one and two generic ones
        // tie. C# first infers `T` per overload and then compares; do that
        // when generic overloads meet in real code.
        if self.mentions(parameter, variables) {
            return Some(Fit::Conversion);
        }
        let Some(ty) = ty else {
            let wanted = lambda_arity(argument);
            let plain = self.context.program.types.non_null(parameter);
            return match self.get(plain) {
                Type::Function { parameters, .. } if parameters.len() == wanted => Some(Fit::Exact),
                Type::Unknown => Some(Fit::Conversion),
                _ => None,
            };
        };
        if ty == parameter {
            return Some(Fit::Exact);
        }
        let literal = self.literal_fits(argument, parameter);
        (literal || self.fits(ty, parameter)).then_some(Fit::Conversion)
    }

    /// E0062: no overload takes these arguments.
    fn no_overload(&mut self, candidates: &[Callee], given: &[String], span: Span) {
        let name = candidates[0].name.clone();
        let overloads = self.signatures(candidates);
        self.report(
            Diagnostic::error(
                "E0062",
                format!("no overload of `{name}` takes these arguments"),
                span,
                format!("this passes ({})", given.join(", ")),
            )
            .with_help(format!("call one of {overloads}")),
        );
    }

    /// E0061: two overloads or more fit equally well.
    fn ambiguous_call(&mut self, tied: &[&Callee], span: Span) {
        let name = tied[0].name.clone();
        let tied: Vec<Callee> = tied.iter().map(|&callee| callee.clone()).collect();
        let overloads = self.signatures(&tied);
        self.report(
            Diagnostic::error(
                "E0061",
                format!("the call to `{name}` is ambiguous"),
                span,
                "more than one overload fits equally well",
            )
            .with_help(format!(
                "convert an argument so that one fits best: {overloads}"
            )),
        );
    }

    /// "`F(Int)` and `F(Float)`", for the help of E0061 and E0062.
    fn signatures(&self, callees: &[Callee]) -> String {
        let shown: Vec<String> = callees
            .iter()
            .map(|callee| {
                let parameters: Vec<String> =
                    callee.parameters.iter().map(|&ty| self.show(ty)).collect();
                format!("`{}({})`", callee.name, parameters.join(", "))
            })
            .collect();
        match shown.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
            None => String::new(),
        }
    }

    /// E0018 for overloads that cannot be told apart: two functions or
    /// methods of the same name, or two constructors of a class, with the
    /// same parameter types. The result does not count: a call does not
    /// say which result it wants.
    pub(crate) fn same_parameters(&mut self) {
        let mut groups: Vec<Vec<SymbolId>> =
            self.context.program.overloads.values().cloned().collect();
        groups.sort();
        for group in groups {
            for (index, &later) in group.iter().enumerate() {
                let earlier = group[..index].iter().copied().find(|&earlier| {
                    let program = &self.context.program;
                    match (
                        program.signatures.get(&earlier),
                        program.signatures.get(&later),
                    ) {
                        (Some(first), Some(second)) => self.same_list(
                            (&first.parameters, first.params),
                            (&second.parameters, second.params),
                        ),
                        _ => false,
                    }
                });
                let Some(earlier) = earlier else {
                    continue;
                };
                let program = &self.context.program;
                let (Some(at), Some(first)) =
                    (program.symbol(later).site, program.symbol(earlier).site)
                else {
                    continue;
                };
                let name = program.symbol(later).name.clone();
                self.enter(at.0);
                let diagnostic = crate::duplicate(self.files, at, &name, first)
                    .with_help("overloads need different parameter types; give one of them another name, or other parameters");
                self.report(diagnostic);
            }
        }
        self.same_constructors();
    }

    /// E0018 for two constructors of one class with the same parameters.
    fn same_constructors(&mut self) {
        let mut classes: Vec<SymbolId> = self.tables.constructors.keys().copied().collect();
        classes.sort();
        for class in classes {
            let constructors = self.tables.constructors[&class].clone();
            for (index, later) in constructors.iter().enumerate() {
                let earlier = constructors[..index].iter().find(|earlier| {
                    self.same_list(
                        (&earlier.parameters, earlier.params),
                        (&later.parameters, later.params),
                    )
                });
                let Some(earlier) = earlier else {
                    continue;
                };
                let Some(site) = self.context.program.symbol(class).site else {
                    continue;
                };
                self.enter(site.0);
                let name = self.name_of(class).to_string();
                let first = crate::place(self.files, site.0, (site.0, earlier.span));
                self.report(
                    Diagnostic::error(
                        "E0018",
                        format!("`{name}` has two constructors with the same parameters"),
                        Span::new(later.span.start, later.span.start + 3),
                        format!("the first one is {first}"),
                    )
                    .with_help("give one of them other parameter types, or merge the two into one"),
                );
            }
        }
    }

    /// Do two parameter lists take the same types?
    fn same_list(
        &self,
        (left, left_params): (&[TypeId], bool),
        (right, right_params): (&[TypeId], bool),
    ) -> bool {
        left_params == right_params
            && left.len() == right.len()
            && left
                .iter()
                .zip(right)
                .all(|(&left, &right)| self.same(left, right))
    }

    /// Does the literal `argument` take the type `parameter`: `200` where a
    /// Byte is expected, `1.5` where a Float32 is (spec chapter 3, "Sized
    /// numbers")?
    pub(crate) fn literal_fits(&self, argument: &Expression, parameter: TypeId) -> bool {
        let plain = self.context.program.types.non_null(parameter);
        match (literal(argument), self.get(plain)) {
            (Some(Literal::Integer(value)), Type::Sized(number)) => match number.range() {
                Some((low, high)) => (low..=high).contains(&value),
                None => true,
            },
            (Some(Literal::Float(value)), Type::Sized(number)) => {
                number.range().is_none() && value.abs() <= f64::from(f32::MAX)
            }
            _ => false,
        }
    }
}

/// Does `fits` beat `other`: at least as good on every argument, and
/// better on one?
fn better(fits: &[Fit], other: &[Fit]) -> bool {
    fits.iter().zip(other).all(|(fit, other)| fit <= other)
        && fits.iter().zip(other).any(|(fit, other)| fit < other)
}

/// The number of parameters of a lambda argument.
fn lambda_arity(argument: &Expression) -> usize {
    match &argument.kind {
        ExpressionKind::Lambda { parameters, .. } => parameters.len(),
        ExpressionKind::Parenthesized(inner) => lambda_arity(inner),
        _ => usize::MAX,
    }
}

/// The value of a number literal, with its sign: `-5` is a literal too.
pub(crate) enum Literal {
    Integer(i128),
    Float(f64),
}

pub(crate) fn literal(expression: &Expression) -> Option<Literal> {
    match &expression.kind {
        ExpressionKind::Integer(value) => Some(Literal::Integer((*value).into())),
        ExpressionKind::Float(value) => Some(Literal::Float(*value)),
        ExpressionKind::Parenthesized(inner) => literal(inner),
        ExpressionKind::Unary {
            operator: UnaryOperator::Negate,
            operand,
        } => match literal(operand)? {
            Literal::Integer(value) => Some(Literal::Integer(-value)),
            Literal::Float(value) => Some(Literal::Float(-value)),
        },
        _ => None,
    }
}
