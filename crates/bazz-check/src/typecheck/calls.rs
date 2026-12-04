//! Calls: `Divide(10, 2)`, `shapes.Map(s => s.Area())`, `new Box<Int>(42)`
//! and `base("circle")`.
//!
//! Entry points: `Checker::call`, `Checker::check_arguments` and `Callee`,
//! the signature of whatever is called. `new` and `base(...)` are in
//! `constructors.rs`; which overload a call means is in `overloads.rs`.
//!
//! Every call is checked the same way, whatever is called: the number of
//! arguments (E0044), then each argument against its parameter. A generic
//! call first works out its type arguments, in two rounds, as C# does:
//!
//! 1. the arguments that are not lambdas are checked first, and each one
//!    binds the type parameters its parameter mentions: in
//!    `nums.Reduce(0, (acc, n) => acc + n)`, the `0` makes `U` an Int;
//! 2. then the lambdas, which can now be given the types of their
//!    parameters: `acc` is a `U`, so an Int. A lambda's result binds what
//!    is still open: in `nums.Map(n => n * n)`, the body gives `U`.
//!
//! A type parameter still open after both rounds cannot be inferred
//! (E0046). Then each constraint is checked (E0034), at the call, so the
//! error points at your code and not inside the generic one.

use bazz_syntax::ast::{Deprecation, Expression, ExpressionKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::lookup::plural;
use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::library::is_number;
use super::members::Member;
use super::relations::Bindings;
use super::report::{a, Place};
use super::Checker;

/// What a call calls: the signature of a function, a method, a function
/// value or a library function, with the class's type arguments already
/// filled in.
#[derive(Clone)]
pub(crate) struct Callee {
    /// How messages name it: `Divide`, `Map`.
    pub(crate) name: String,
    /// The function or method declared in the program, when it is one;
    /// `None` for the library, a function value or a constructor.
    pub(crate) symbol: Option<SymbolId>,
    /// The type parameters each call fills in.
    pub(crate) type_parameters: Vec<SymbolId>,
    pub(crate) parameters: Vec<TypeId>,
    pub(crate) result: TypeId,
    /// The last parameter is a `params` List: it collects the arguments
    /// left over, each of its element type (spec chapter 4).
    pub(crate) params: bool,
    /// For a constructor: its position among the constructors of its
    /// class, in source order. A constructor has no name, so this is how
    /// the overload chosen is written down (`Program::constructor_calls`).
    pub(crate) constructor: Option<usize>,
    /// Marked `throws`, or a function value of a throwing type: a call
    /// can throw (spec chapter 10).
    pub(crate) throws: bool,
    /// A library method that takes a function, such as `Map`: a call
    /// throws when a function it is given can throw.
    pub(crate) rethrows: bool,
    /// The `- Deprecated` section of a library method's doc comment: a
    /// use of it gets W0013 (`deprecation.rs`).
    pub(crate) deprecation: Option<Deprecation>,
}

impl Callee {
    pub(crate) fn new(name: &str, parameters: Vec<TypeId>, result: TypeId) -> Callee {
        Callee {
            name: name.to_string(),
            symbol: None,
            type_parameters: Vec::new(),
            parameters,
            result,
            params: false,
            constructor: None,
            throws: false,
            rethrows: false,
            deprecation: None,
        }
    }

    pub(crate) fn substitute(mut self, checker: &mut Checker, map: &Bindings) -> Callee {
        for parameter in &mut self.parameters {
            *parameter = checker.substitute(*parameter, map);
        }
        self.result = checker.substitute(self.result, map);
        self
    }
}

/// The type of an argument after the first round, or the lambda left for
/// the second.
enum Argument {
    Checked(TypeId),
    Lambda,
}

impl Checker<'_> {
    /// The callee of a declared function or method, from its signature.
    pub(crate) fn callee_of(&mut self, symbol: SymbolId) -> Callee {
        let name = self.name_of(symbol).to_string();
        let callee = match self.context.program.signatures.get(&symbol) {
            Some(signature) => Callee {
                type_parameters: signature.type_parameters.clone(),
                params: signature.params,
                throws: signature.throws,
                ..Callee::new(&name, signature.parameters.clone(), signature.result)
            },
            None => Callee::new(&name, Vec::new(), self.common.unknown),
        };
        Callee {
            symbol: Some(symbol),
            ..callee
        }
    }

    /// A function value as a callee: `f(x)` where `f` is a parameter of
    /// type `(Int) => Int`.
    fn callee_of_value(&mut self, ty: TypeId, callee: &Expression) -> Option<Callee> {
        let name = self
            .short(callee.span)
            .unwrap_or("this function")
            .to_string();
        match self.get(ty) {
            Type::Function {
                parameters,
                result,
                throws,
            } => Some(Callee {
                throws,
                ..Callee::new(&name, parameters, result)
            }),
            Type::Unknown => None,
            Type::Nullable(inner) if matches!(self.get(inner), Type::Function { .. }) => {
                self.may_be_null(callee, ty);
                self.callee_of_value(inner, callee)
            }
            _ => {
                let shown = self.show(ty);
                self.report(
                    Diagnostic::error(
                        "E0043",
                        format!("`{name}` is {}, not a function", a(&shown)),
                        callee.span,
                        "this cannot be called",
                    )
                    .with_help("call a function or a method, or remove the `( )`"),
                );
                None
            }
        }
    }

    /// `callee(arguments)`, with written type arguments when there are any.
    pub(crate) fn call(
        &mut self,
        call: &Expression,
        callee: &Expression,
        type_arguments: &[bazz_syntax::ast::Type],
        arguments: &[Expression],
    ) -> TypeId {
        let explicit: Vec<TypeId> = type_arguments.iter().map(|ty| self.written(ty)).collect();
        let found = match &callee.kind {
            ExpressionKind::Name => self.symbol_at(callee.span).and_then(|symbol| {
                let member = self.declaration(symbol, callee.span);
                self.callee_of_member(member, callee, callee.span, arguments, call.span)
            }),
            ExpressionKind::Member { object, name } => {
                let member = self.member(object, *name, arguments.len());
                let found = self.callee_of_member(member, callee, *name, arguments, call.span);
                if let Some(found) = &found {
                    self.library_rules(found, object, *name);
                }
                found
            }
            ExpressionKind::Base => {
                let found = self
                    .base_constructor(callee.span)
                    .and_then(|overloads| self.choose(overloads, arguments, call.span));
                self.record_constructor(found.as_ref(), callee.span);
                found
            }
            _ => {
                let ty = self.expression(callee, None);
                self.callee_of_value(ty, callee)
            }
        };
        let Some(found) = found else {
            for argument in arguments {
                self.expression(argument, None);
            }
            return self.common.unknown;
        };
        let shown = self.intern(Type::Function {
            parameters: found.parameters.clone(),
            result: found.result,
            throws: found.throws,
        });
        self.context
            .program
            .expression_types
            .insert((self.file, callee.span), shown);
        let ty = self.check_arguments(&found, &explicit, arguments, call.span);
        self.call_throws(&found, callee, arguments, call.span);
        if let ExpressionKind::Member { object, .. } = &callee.kind {
            if found.name == "Format" && found.symbol.is_none() {
                self.format_template(&found, object, arguments);
            }
        }
        ty
    }

    /// What a member called with `arguments` calls: the method, the one
    /// overload that fits best, or a function value. The overload chosen is
    /// recorded as what the name at `name` means.
    fn callee_of_member(
        &mut self,
        member: Member,
        callee: &Expression,
        name: Span,
        arguments: &[Expression],
        call: Span,
    ) -> Option<Callee> {
        let found = match member {
            Member::Method(found) => Some(found),
            Member::Overloads(overloads) => self.choose(overloads, arguments, call),
            Member::Value(ty) => return self.callee_of_value(ty, callee),
        };
        if let Some(symbol) = found.as_ref().and_then(|found| found.symbol) {
            self.context
                .program
                .resolutions
                .insert((self.file, name), symbol);
        }
        found
    }

    /// A rule of a library method that a signature cannot say: `Sum`
    /// needs a list of numbers.
    fn library_rules(&mut self, callee: &Callee, object: &Expression, name: Span) {
        let receiver = self
            .context
            .program
            .expression_types
            .get(&(self.file, object.span))
            .copied();
        let Some(receiver) = receiver else {
            return;
        };
        let result = self.get(callee.result);
        if callee.name == "Sum" && !is_number(&result) && result != Type::Unknown {
            if let Type::List(_) = self.get(receiver) {
                let shown = self.show(receiver);
                self.report(
                    Diagnostic::error(
                        "E0043",
                        format!("`Sum` needs a list of numbers, and this is {}", a(&shown)),
                        name,
                        "only a List<Int> or a List<Float> has a sum",
                    )
                    .with_help("use `Reduce` to combine other values"),
                );
            }
        }
    }

    /// Checks the arguments of a call against `callee` and returns the
    /// type of the call.
    pub(crate) fn check_arguments(
        &mut self,
        callee: &Callee,
        explicit: &[TypeId],
        arguments: &[Expression],
        span: Span,
    ) -> TypeId {
        let Some(parameters) = self.parameters_of_call(callee, arguments) else {
            self.argument_count(callee, arguments.len(), span);
            for argument in arguments {
                self.expression(argument, None);
            }
            return callee.result;
        };
        let variables = callee.type_parameters.clone();
        let mut bindings = Bindings::new();
        if !explicit.is_empty() || variables.is_empty() {
            if explicit.len() != variables.len() {
                self.type_argument_count(callee, explicit.len(), span);
            }
            bindings.extend(variables.iter().copied().zip(explicit.iter().copied()));
        }
        // Round 1: every argument but the lambdas.
        let mut checked = Vec::new();
        for (argument, &parameter) in arguments.iter().zip(&parameters) {
            if is_lambda(argument) {
                checked.push(Argument::Lambda);
                continue;
            }
            let parameter = self.substitute(parameter, &bindings);
            let expected = (!self.mentions(parameter, &variables)).then_some(parameter);
            let ty = self.expression(argument, expected);
            self.bind(parameter, ty, &variables, &mut bindings);
            checked.push(Argument::Checked(ty));
        }
        // Round 2: the lambdas, with what round 1 found.
        for (index, (argument, &parameter)) in arguments.iter().zip(&parameters).enumerate() {
            if let Argument::Lambda = checked[index] {
                let parameter = self.substitute(parameter, &bindings);
                let open = self.open(parameter, &variables, &bindings);
                let ty = self.expression(argument, Some(open));
                self.bind(parameter, ty, &variables, &mut bindings);
                checked[index] = Argument::Checked(ty);
            }
        }
        // An argument that is already a mistake says nothing; the call
        // need not add that it cannot infer from it.
        let mistaken = checked.iter().any(
            |argument| matches!(argument, Argument::Checked(ty) if self.get(*ty) == Type::Unknown),
        );
        // A function that returns nothing fits a callback whose result type
        // is a type parameter, as `U` of `ForEach<U>`: nothing is the answer
        // `U` waits for, so that `U` is not a type that cannot be inferred.
        // Only that `U`: another parameter that nothing tells still is.
        let answered_by_nothing: Vec<SymbolId> = checked
            .iter()
            .zip(&parameters)
            .filter_map(|(argument, &parameter)| {
                let Argument::Checked(ty) = argument else {
                    return None;
                };
                match (self.get(*ty), self.get(parameter)) {
                    (
                        Type::Function { result: given, .. },
                        Type::Function { result: wanted, .. },
                    ) if self.get(given) == Type::Nothing => match self.get(wanted) {
                        Type::Parameter(variable) => Some(variable),
                        _ => None,
                    },
                    _ => None,
                }
            })
            .collect();
        for &variable in &variables {
            if let std::collections::hash_map::Entry::Vacant(open) = bindings.entry(variable) {
                open.insert(self.common.unknown);
                if !mistaken && !answered_by_nothing.contains(&variable) {
                    self.cannot_infer(callee, variable, span);
                }
            }
        }
        self.check_constraints(callee, &variables, &bindings, span);
        // The type arguments of a call of a generic function or method of
        // the program, for `typeof(T)` while it runs.
        if callee.symbol.is_some() && !variables.is_empty() {
            let arguments = variables
                .iter()
                .map(|variable| bindings[variable])
                .collect();
            self.context
                .program
                .type_arguments
                .insert((self.file, span), arguments);
        }
        for ((argument, &parameter), checked) in arguments.iter().zip(&parameters).zip(checked) {
            if let Argument::Checked(ty) = checked {
                let parameter = self.substitute(parameter, &bindings);
                self.expect(ty, parameter, argument, Place::Argument(&callee.name));
            }
        }
        self.substitute(callee.result, &bindings)
    }

    /// The parameter type of each of `count` arguments: the parameters
    /// themselves, or, with `params`, the fixed ones and then the element
    /// type of the `params` List once for each argument left over. `None`
    /// when `count` cannot match.
    /// The parameter type of each argument of a call, as `parameters_for`
    /// says, except that a List of exactly the `params` type, in the
    /// place of the `params` parameter, is passed as that List, not
    /// collected as one element of a new one (spec chapter 4).
    pub(crate) fn parameters_of_call(
        &mut self,
        callee: &Callee,
        arguments: &[Expression],
    ) -> Option<Vec<TypeId>> {
        if self.passes_params_list(callee, arguments) {
            return Some(callee.parameters.clone());
        }
        self.parameters_for(callee, arguments.len())
    }

    /// Is the last argument a List of exactly the `params` type? It is
    /// typed once to see, without reporting anything; the call checks it
    /// again the normal way.
    pub(crate) fn passes_params_list(&mut self, callee: &Callee, arguments: &[Expression]) -> bool {
        let (Some(&list), Some(last)) = (callee.parameters.last(), arguments.last()) else {
            return false;
        };
        if !callee.params || arguments.len() != callee.parameters.len() || is_lambda(last) {
            return false;
        }
        if !matches!(self.get(list), Type::List(_)) || self.mentions(list, &callee.type_parameters)
        {
            return false;
        }
        let saved = self.context.diagnostics.len();
        let ty = self.expression(last, Some(list));
        self.context.diagnostics.truncate(saved);
        ty == list
    }

    pub(crate) fn parameters_for(&self, callee: &Callee, count: usize) -> Option<Vec<TypeId>> {
        if !callee.params {
            return (count == callee.parameters.len()).then(|| callee.parameters.clone());
        }
        let (&list, fixed) = callee.parameters.split_last()?;
        if count < fixed.len() {
            return None;
        }
        let element = match self.get(list) {
            Type::List(element) => element,
            _ => self.common.unknown,
        };
        let mut parameters = fixed.to_vec();
        parameters.resize(count, element);
        Some(parameters)
    }

    /// `ty` with the type parameters that are still open made `Unknown`,
    /// so a lambda sees only what is known and infers the rest.
    fn open(&mut self, ty: TypeId, variables: &[SymbolId], bindings: &Bindings) -> TypeId {
        let mut open = bindings.clone();
        for &variable in variables {
            open.entry(variable).or_insert(self.common.unknown);
        }
        self.substitute(ty, &open)
    }

    /// E0034: a type argument must implement the interfaces of its
    /// `where` constraint.
    fn check_constraints(
        &mut self,
        callee: &Callee,
        variables: &[SymbolId],
        bindings: &Bindings,
        span: Span,
    ) {
        for &variable in variables {
            let argument = bindings[&variable];
            let constraints = self
                .tables
                .constraints
                .get(&variable)
                .cloned()
                .unwrap_or_default();
            for written in constraints {
                let constraint = self.substitute(written, bindings);
                if !self.meets(argument, constraint) {
                    self.unmet_constraint(
                        &callee.name,
                        variable,
                        argument,
                        (written, constraint),
                        span,
                    );
                }
            }
        }
    }

    /// Does the type argument `argument` meet `constraint`? It must
    /// implement it; and when the constraint asks for a static method, it
    /// must be a type that has one of its own, which an interface is not
    /// (spec chapter 7, "Static methods through a type parameter").
    pub(crate) fn meets(&mut self, argument: TypeId, constraint: TypeId) -> bool {
        self.fits(argument, constraint) && self.static_promise(argument, constraint).is_none()
    }

    /// The first static method that `constraint`, or an interface it
    /// extends, asks of an `argument` that is an interface: `IParsable.Parse`.
    fn static_promise(&mut self, argument: TypeId, constraint: TypeId) -> Option<String> {
        let (Type::Interface { .. }, Type::Interface { symbol, .. }) =
            (self.get(argument), self.get(constraint))
        else {
            return None;
        };
        let mut interfaces = Vec::new();
        self.all_interfaces(&[symbol], &mut interfaces);
        for interface in interfaces {
            let info = self.context.program.class_info(interface)?.clone();
            let mut names: Vec<_> = info.members.iter().collect();
            names.sort();
            for (name, &first) in names {
                let overloads = self.context.program.overloads_of(first);
                if overloads.into_iter().any(|member| {
                    matches!(self.context.program.symbol(member).kind, SymbolKind::Method)
                        && self.is_static_member(member)
                }) {
                    return Some(format!("{}.{name}", self.name_of(interface)));
                }
            }
        }
        None
    }

    pub(crate) fn unmet_constraint(
        &mut self,
        owner: &str,
        variable: SymbolId,
        argument: TypeId,
        (written, constraint): (TypeId, TypeId),
        span: Span,
    ) {
        if let Some(promise) = self.static_promise(argument, constraint) {
            let (shown, parameter) = (self.show(argument), self.name_of(variable).to_string());
            self.report(
                Diagnostic::error(
                    "E0034",
                    format!("`{shown}` is an interface, and has no `{promise}` of its own"),
                    span,
                    format!("here `{parameter}` is {shown}"),
                )
                .with_help(format!(
                    "{owner} may call `{parameter}.{}`: pass a type that implements {} itself, such as a class",
                    promise.rsplit('.').next().unwrap_or(&promise),
                    self.show(constraint)
                )),
            );
            return;
        }
        let (argument, written, constraint) = (
            self.show(argument),
            self.show(written),
            self.show(constraint),
        );
        let parameter = self.name_of(variable).to_string();
        self.report(
            Diagnostic::error(
                "E0034",
                format!("`{argument}` does not implement `{constraint}`"),
                span,
                format!("here `{parameter}` is {argument}"),
            )
            .with_help(format!(
                "{owner} needs `{parameter} : {written}`: pass values whose class implements {constraint}"
            )),
        );
    }

    /// E0044 for a call.
    fn argument_count(&mut self, callee: &Callee, given: usize, span: Span) {
        let wanted = callee.parameters.len() - usize::from(callee.params);
        let name = &callee.name;
        let mut parameters: Vec<String> =
            callee.parameters.iter().map(|&id| self.show(id)).collect();
        if let Some(last) = parameters.last_mut().filter(|_| callee.params) {
            *last = format!("params {last}");
        }
        self.report(
            Diagnostic::error(
                "E0044",
                format!(
                    "`{name}` takes {}{wanted} argument{}, but {given} {} given",
                    if callee.params { "at least " } else { "" },
                    plural(wanted),
                    if given == 1 { "is" } else { "are" }
                ),
                span,
                format!("this call has {given} argument{}", plural(given)),
            )
            .with_help(format!(
                "pass one value for each parameter: {name}({})",
                parameters.join(", ")
            )),
        );
    }

    fn type_argument_count(&mut self, callee: &Callee, given: usize, span: Span) {
        let wanted = callee.type_parameters.len();
        let name = &callee.name;
        let help = match wanted {
            0 => format!("`{name}` is not generic: remove the `<...>`"),
            _ => format!(
                "write {wanted} type argument{}, or none and let them be inferred",
                plural(wanted)
            ),
        };
        self.report(
            Diagnostic::error(
                "E0044",
                format!(
                    "`{name}` takes {wanted} type argument{}, but {given} {} written",
                    plural(wanted),
                    if given == 1 { "is" } else { "are" }
                ),
                span,
                format!("this call has {given} type argument{}", plural(given)),
            )
            .with_help(help),
        );
    }

    /// E0046: a type argument of a call that nothing tells.
    fn cannot_infer(&mut self, callee: &Callee, variable: SymbolId, span: Span) {
        let parameter = self.name_of(variable).to_string();
        let name = &callee.name;
        self.report(
            Diagnostic::error(
                "E0046",
                format!("the type `{parameter}` of `{name}` cannot be inferred here"),
                span,
                format!("no argument says what `{parameter}` is"),
            )
            .with_help(format!("write it: `{name}<...>(...)`")),
        );
    }
}

pub(crate) fn is_lambda(expression: &Expression) -> bool {
    match &expression.kind {
        ExpressionKind::Lambda { .. } => true,
        ExpressionKind::Parenthesized(inner) => is_lambda(inner),
        _ => false,
    }
}
