//! The members of a value: `c.radius`, `shapes.Length`, `Shape.Largest`,
//! `base.Describe`, and a bare `radius` inside a method of its class.
//!
//! Entry points: `Checker::member` (the `.name` after an expression) and
//! `Checker::this_member` (a bare name that phase B found among the
//! members of the current class).
//!
//! Phase B left these names open, because which `radius` you mean depends
//! on the type of the value before the dot. Here the type is known, so the
//! member is looked up in that type: in its class and the classes and
//! interfaces it inherits, in the constraints of a type parameter, or in
//! the built-in library. The member found is written to
//! `Program::resolutions`, as phase B does for every other name.
//!
//! A member of a generic class is declared with its type parameters: the
//! `value: T` of `Box<T>`. Seen through a `Box<Int>`, it is an `Int`. So
//! the member's type is *substituted*: `T` is replaced with the argument
//! the value's type gives it.

use bazz_syntax::ast::{Deprecation, Expression, ExpressionKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::resolve::Walker;
use crate::symbols::{SymbolId, SymbolKind};
use crate::types::{Type, TypeId};

use super::calls::Callee;
use super::library::LibraryMember;
use super::relations::Bindings;
use super::report::a;
use super::Checker;

/// What a member gives: a value (a field, a property, a constant), a
/// method to call, or several methods of one name, which a call chooses
/// between (`overloads.rs`).
pub(crate) enum Member {
    Value(TypeId),
    Method(Callee),
    Overloads(Vec<Callee>),
}

impl Checker<'_> {
    /// `object.name`, called with `arguments` arguments (0 when it is not
    /// a call).
    pub(crate) fn member(&mut self, object: &Expression, name: Span, arguments: usize) -> Member {
        let unknown = Member::Value(self.common.unknown);
        let qualifier = self.final_symbol(object);
        let qualifier_kind =
            qualifier.map(|symbol| self.context.program.symbol(symbol).kind.clone());
        match qualifier_kind {
            // `Geo.Square`: phase B already found the declaration.
            Some(SymbolKind::Namespace(_)) => match self.symbol_at(name) {
                Some(symbol) => self.declaration(symbol, name),
                None => unknown,
            },
            // `Shape.Largest`, `Color.Red`: a static member, through the
            // class or the enum.
            Some(SymbolKind::Class(_) | SymbolKind::Interface(_) | SymbolKind::Enum(_)) => {
                self.static_member(qualifier.expect("a class"), name)
            }
            // `T.Parse(text)`: a static method the constraints of `T`
            // promise, run on the type `T` stands for.
            Some(SymbolKind::TypeParameter) => {
                self.static_through_parameter(qualifier.expect("a type parameter"), name)
            }
            // `Console.WriteLine`, `Int.Parse`: a static function of the
            // library, through its type.
            Some(SymbolKind::BuiltinType) => {
                let ty = self.name_of(qualifier.expect("a type")).to_string();
                match self.library_static(&ty, self.text(name)) {
                    Some(callee) => {
                        self.note_deprecated(name, &callee.deprecation);
                        Member::Method(callee)
                    }
                    None => {
                        let text = self.text(name);
                        self.report(
                            Diagnostic::error(
                                "E0010",
                                format!("`{text}` is not defined in {ty}"),
                                name,
                                format!("{ty} has no static member with this name"),
                            )
                            .with_help("check the spelling; a member of each value is used through a value, not the type"),
                        );
                        unknown
                    }
                }
            }
            _ if matches!(object.kind, ExpressionKind::Base) => self.base_member(object, name),
            _ => {
                let receiver = self.expression(object, None);
                self.member_of(receiver, object, name, arguments)
            }
        }
    }

    /// The symbol a name, or a dotted name, stands for, when phase B
    /// resolved it: `Shape` in `Shape.Largest`, `Geo` in `Geo.Square`.
    pub(crate) fn final_symbol(&self, expression: &Expression) -> Option<SymbolId> {
        match &expression.kind {
            ExpressionKind::Name => self.symbol_at(expression.span),
            ExpressionKind::Member { object, name } => {
                let qualifier = self.final_symbol(object)?;
                matches!(
                    self.context.program.symbol(qualifier).kind,
                    SymbolKind::Namespace(_)
                )
                .then(|| self.symbol_at(*name))
                .flatten()
            }
            _ => None,
        }
    }

    /// The member `name` of a value of type `receiver`.
    pub(crate) fn member_of(
        &mut self,
        receiver: TypeId,
        object: &Expression,
        name: Span,
        arguments: usize,
    ) -> Member {
        let text = self.text(name);
        match self.get(receiver) {
            Type::Unknown => return Member::Value(receiver),
            Type::Class { symbol, .. } | Type::Interface { symbol, .. } | Type::Enum(symbol) => {
                return match self.context.program.find_member(symbol, text) {
                    Some(member) => self.instance_member(receiver, member, name),
                    None if matches!(self.get(receiver), Type::Enum(_)) => {
                        match self.library_member(receiver, text, arguments) {
                            Some(LibraryMember::Method(callee)) => {
                                self.note_deprecated(name, &callee.deprecation);
                                Member::Method(callee)
                            }
                            _ => self.not_a_member(receiver, name),
                        }
                    }
                    // A class derived from Error has its members:
                    // `Message` and `Inner`.
                    None if self.context.program.is_error_class(symbol) => {
                        let error = self.common.error;
                        match self.library_member(error, text, arguments) {
                            Some(member) => self.library_result(name, member),
                            None => self.not_a_member(receiver, name),
                        }
                    }
                    None => self.inherited_from_object(receiver, name),
                };
            }
            Type::Parameter(parameter) => {
                return self.constrained_member(receiver, parameter, name)
            }
            Type::Anonymous(fields) => {
                return match fields.iter().find(|(field, _)| field == text) {
                    Some(&(_, ty)) => Member::Value(ty),
                    None => self.inherited_from_object(receiver, name),
                };
            }
            _ => {}
        }
        match self.library_member(receiver, text, arguments) {
            Some(member) => self.library_result(name, member),
            None => match self.get(receiver) {
                Type::Nullable(inner) => {
                    self.may_be_null(object, receiver);
                    self.member_of(inner, object, name, arguments)
                }
                _ => self.not_a_member(receiver, name),
            },
        }
    }

    /// A member of a built-in type as the checker's `Member`; a use of a
    /// deprecated one is noted for W0013.
    fn library_result(&mut self, name: Span, member: LibraryMember) -> Member {
        match member {
            LibraryMember::Property(ty, deprecation) => {
                self.note_deprecated(name, &deprecation);
                Member::Value(ty)
            }
            LibraryMember::Method(callee) => {
                self.note_deprecated(name, &callee.deprecation);
                Member::Method(callee)
            }
        }
    }

    /// Writes down a use of a deprecated library member. The built-in
    /// types have no symbols, so `deprecation.rs` cannot find the use
    /// among the resolutions: it reads these notes instead.
    fn note_deprecated(&mut self, name: Span, deprecation: &Option<Deprecation>) {
        let label = format!("`{}`", self.text(name));
        self.note_deprecated_use(name, label, deprecation);
    }

    /// `label` is how the warning names the use: `` `Upper` ``, or `this
    /// constructor of `Error``.
    pub(crate) fn note_deprecated_use(
        &mut self,
        span: Span,
        label: String,
        deprecation: &Option<Deprecation>,
    ) {
        if let Some(deprecation) = deprecation {
            let note = (self.file, span, label, deprecation.clone());
            self.context.library_uses.push(note);
        }
    }

    /// A member every value has, because every type derives from `Object`
    /// (`ToString`), or E0010.
    fn inherited_from_object(&mut self, receiver: TypeId, name: Span) -> Member {
        match self.object_member(self.text(name)) {
            Some(callee) => Member::Method(callee),
            None => self.not_a_member(receiver, name),
        }
    }

    /// E0010: the type has no member with this name.
    fn not_a_member(&mut self, receiver: TypeId, name: Span) -> Member {
        let text = self.text(name);
        let shown = self.show(receiver);
        self.report(
            Diagnostic::error(
                "E0010",
                format!("`{text}` is not defined in {shown}"),
                name,
                format!("{shown} has no member with this name"),
            )
            .with_help("check the spelling, and the type of the value before the dot"),
        );
        Member::Value(self.common.unknown)
    }

    /// Records `member` for the name at `span` and checks that this code
    /// may see it (E0021).
    pub(crate) fn visible_member(&mut self, member: SymbolId, span: Span) {
        let program = &self.context.program;
        let target = program.symbol(member);
        let visible =
            program.is_visible(target.visibility, target.parent, self.class, self.namespace);
        self.context
            .program
            .resolutions
            .insert((self.file, span), member);
        if !visible {
            let mut walker = Walker::new(self.context, self.files, self.file);
            walker.class = self.class;
            walker.hidden(member, span);
        }
    }

    pub(crate) fn is_static_member(&self, member: SymbolId) -> bool {
        match self.context.program.symbol(member).kind {
            SymbolKind::Field => self
                .tables
                .fields
                .get(&member)
                .is_some_and(|field| field.is_static),
            SymbolKind::Method => self
                .context
                .program
                .signatures
                .get(&member)
                .is_some_and(|signature| signature.is_static),
            SymbolKind::Property => self
                .tables
                .properties
                .get(&member)
                .is_some_and(|property| property.is_static),
            SymbolKind::Const | SymbolKind::EnumValue => true,
            _ => false,
        }
    }

    /// A member of an object: fields and methods. A static one belongs to
    /// the class, not to the object (E0048).
    fn instance_member(&mut self, receiver: TypeId, member: SymbolId, name: Span) -> Member {
        self.visible_member(member, name);
        if self.is_static_member(member) {
            let text = self.text(name);
            let class = self.show(receiver);
            // A static method of an interface runs through the type that
            // keeps the promise: `T.Parse`, not `IParsable.Parse` (E0081).
            let through = match self.get(receiver) {
                Type::Parameter(parameter) if self.is_interface_method(member) => {
                    self.name_of(parameter).to_string()
                }
                _ => self
                    .name_of(
                        self.context
                            .program
                            .symbol(member)
                            .parent
                            .expect("a member"),
                    )
                    .to_string(),
            };
            self.no_object(
                name,
                format!("`{text}` is static: it belongs to the class, not to an object"),
                format!("this is reached through {}", a(&class)),
                &format!("use it through the class: `{through}.{text}`"),
            );
        }
        let owner = self
            .context
            .program
            .symbol(member)
            .parent
            .expect("a member has a class");
        let map = match self.instance_of(receiver, owner) {
            Some(instance) => self.arguments_of(instance),
            None => Bindings::new(),
        };
        self.declared_member(member, &map)
    }

    /// The type of a declared field, property or method, with `map`
    /// filled in.
    pub(crate) fn declared_member(&mut self, member: SymbolId, map: &Bindings) -> Member {
        match self.context.program.symbol(member).kind {
            SymbolKind::Method | SymbolKind::Function => self.callable(member, map),
            _ => {
                let ty = self.symbol_type(member);
                Member::Value(self.substitute(ty, map))
            }
        }
    }

    /// `Color.FromInt(n)`, which every enum has: the value numbered `n`.
    /// It throws a `ConversionError` when no value has that number (spec
    /// chapter 6), so it is marked `throws`.
    fn enum_from_int(&mut self, enumeration: TypeId) -> Callee {
        super::library::throwing(Callee::new("FromInt", vec![self.common.int], enumeration))
    }

    /// `Shape.Largest`: a static member reached through its class.
    fn static_member(&mut self, class: SymbolId, name: Span) -> Member {
        let text = self.text(name);
        let Some(member) = self.context.program.find_member(class, text) else {
            let class_type = self.this_type(class);
            if text == "FromInt" && matches!(self.get(class_type), Type::Enum(_)) {
                return Member::Method(self.enum_from_int(class_type));
            }
            return self.not_a_member(class_type, name);
        };
        self.visible_member(member, name);
        if !self.is_static_member(member) {
            let class_name = self.name_of(class).to_string();
            self.no_object(
                name,
                format!("`{text}` needs an object, but `{class_name}` is a class"),
                format!("`{text}` belongs to each {class_name}, not to the class"),
                "use it through an object, such as one made with `new`",
            );
        } else if self.is_interface_method(member) {
            self.static_without_body(member, name);
        }
        self.declared_member(member, &Bindings::new())
    }

    /// Is `member` a method declared by an interface?
    fn is_interface_method(&self, member: SymbolId) -> bool {
        let program = &self.context.program;
        matches!(program.symbol(member).kind, SymbolKind::Method)
            && program
                .symbol(member)
                .parent
                .is_some_and(|owner| matches!(program.symbol(owner).kind, SymbolKind::Interface(_)))
    }

    /// E0081: `IParsable.Parse(...)`. A static method of an interface is a
    /// promise each class keeps with its own; the interface has no body
    /// to run.
    fn static_without_body(&mut self, member: SymbolId, name: Span) {
        let text = self.text(name).to_string();
        let owner = self.owner_name(member);
        self.report(
            Diagnostic::error(
                "E0081",
                format!("`{owner}.{text}` is a static method of an interface, called through the interface"),
                name,
                format!("`{owner}.{text}` has no body to run"),
            )
            .with_help(format!(
                "call it through a class that implements {owner}, or through a type parameter constrained by it: `T.{text}(...)`"
            )),
        );
    }

    /// `T.Parse(text)`: a static method of an interface that a `where`
    /// constraint of `T` names (spec chapter 7). Every type argument `T`
    /// stands for has it, so the call runs that type's own. An instance
    /// method there needs an object (E0048); a name no constraint
    /// declares is E0035.
    fn static_through_parameter(&mut self, parameter: SymbolId, name: Span) -> Member {
        let text = self.text(name);
        let receiver = self.intern(Type::Parameter(parameter));
        let constraints = self
            .tables
            .constraints
            .get(&parameter)
            .cloned()
            .unwrap_or_default();
        for constraint in constraints {
            let Type::Interface { symbol, .. } = self.get(constraint) else {
                continue;
            };
            let Some(member) = self.context.program.find_member(symbol, text) else {
                continue;
            };
            self.visible_member(member, name);
            if !self.is_static_member(member) {
                let parameter_name = self.name_of(parameter).to_string();
                self.no_object(
                    name,
                    format!("`{text}` needs an object, but `{parameter_name}` is a type"),
                    format!("`{text}` belongs to each {parameter_name}, not to the type"),
                    &format!("call it on a value of type `{parameter_name}`"),
                );
            }
            let owner = self
                .context
                .program
                .symbol(member)
                .parent
                .expect("a member has an interface");
            let map = match self.instance_of(receiver, owner) {
                Some(instance) => self.arguments_of(instance),
                None => Bindings::new(),
            };
            return self.declared_member(member, &map);
        }
        self.missing_from_constraints(parameter, name)
    }

    /// A bare name that phase B found among the members of the class:
    /// `radius` for `this.radius`, `Area()` for `this.Area()`.
    pub(crate) fn this_member(&mut self, member: SymbolId, span: Span) -> Member {
        let Some(class) = self.class else {
            return Member::Value(self.common.unknown);
        };
        if self.is_static_member(member) {
            return self.declared_member(member, &Bindings::new());
        }
        if self.is_static {
            let text = self.text(span);
            let here = self.here();
            self.no_object(
                span,
                format!("`{text}` needs an object, and {here} is static"),
                format!("`{text}` belongs to each object, and a static member has none"),
                "pass the object as a parameter, or remove `static`",
            );
        }
        let this = self.this_type(class);
        let owner = self
            .context
            .program
            .symbol(member)
            .parent
            .expect("a member has a class");
        let map = match self.instance_of(this, owner) {
            Some(instance) => self.arguments_of(instance),
            None => Bindings::new(),
        };
        self.declared_member(member, &map)
    }

    /// `base.Describe()`: a member of the base class, from an instance
    /// method of the derived class. An abstract method has no code to run,
    /// so calling it through `base` is E0065.
    fn base_member(&mut self, object: &Expression, name: Span) -> Member {
        let Some(base) = self.base_type(object.span) else {
            return Member::Value(self.common.unknown);
        };
        let member = self.member_of(base, object, name, 0);
        let is_abstract = self.symbol_at(name).is_some_and(|symbol| {
            self.tables
                .functions
                .get(&symbol)
                .is_some_and(|(_, function)| function.is_abstract)
        });
        if is_abstract {
            let text = self.text(name);
            let owner = self.owner_name(self.symbol_at(name).expect("found"));
            self.report(
                Diagnostic::error(
                    "E0065",
                    format!("`base.{text}` calls an abstract method"),
                    name,
                    format!("`{owner}.{text}` has no body to run"),
                )
                .with_help(format!(
                    "call `{text}()` without `base.`, or give `{owner}.{text}` a body"
                )),
            );
        }
        member
    }

    /// The base class of the class being checked, as seen from `base`, or
    /// E0048 where there is none.
    pub(crate) fn base_type(&mut self, span: Span) -> Option<TypeId> {
        let base = self.class.and_then(|class| {
            let supertypes = self.tables.supertypes.get(&class)?;
            supertypes.first().copied().filter(|&ty| {
                matches!(
                    self.get(ty),
                    Type::Class { .. } | Type::Error | Type::BuiltinError(_)
                )
            })
        });
        match base {
            Some(base) if !self.is_static => Some(base),
            _ => {
                self.no_object(
                    span,
                    "`base` is used where there is no base class object".into(),
                    "`base` needs a method or constructor of a derived class".into(),
                    "use `base` inside a class that derives from another, outside static functions",
                );
                None
            }
        }
    }

    /// A member of a value of type parameter `T`: only what the `where`
    /// constraints of `T` promise (spec chapter 7). Anything else is E0035.
    fn constrained_member(&mut self, receiver: TypeId, parameter: SymbolId, name: Span) -> Member {
        let text = self.text(name);
        let constraints = self
            .tables
            .constraints
            .get(&parameter)
            .cloned()
            .unwrap_or_default();
        for constraint in constraints {
            let Type::Interface { symbol, .. } = self.get(constraint) else {
                continue;
            };
            if let Some(member) = self.context.program.find_member(symbol, text) {
                return self.instance_member(receiver, member, name);
            }
        }
        if let Some(callee) = self.object_member(text) {
            return Member::Method(callee);
        }
        self.missing_from_constraints(parameter, name)
    }

    /// E0035: no constraint of the type parameter declares `name`.
    fn missing_from_constraints(&mut self, parameter: SymbolId, name: Span) -> Member {
        let text = self.text(name);
        let parameter_name = self.name_of(parameter).to_string();
        let owner = self
            .context
            .program
            .symbol(parameter)
            .parent
            .map(|owner| self.name_of(owner).to_string())
            .unwrap_or_default();
        self.report(
            Diagnostic::error(
                "E0035",
                format!("`{text}` is not available on `{parameter_name}`"),
                name,
                format!("`{parameter_name}` has no constraint that provides `{text}`"),
            )
            .with_help(format!(
                "add `where {parameter_name} : I` to {owner}, where `I` is an interface that declares `{text}()`"
            )),
        );
        Member::Value(self.common.unknown)
    }
}
