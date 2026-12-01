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

use bazz_syntax::ast::{Expression, ExpressionKind};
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
            // `Console.WriteLine`, `Int.Parse`: a static function of the
            // library, through its type.
            Some(SymbolKind::BuiltinType) => {
                let ty = self.name_of(qualifier.expect("a type")).to_string();
                match self.library_static(&ty, self.text(name)) {
                    Some(callee) => Member::Method(callee),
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
                            Some(LibraryMember::Method(callee)) => Member::Method(callee),
                            _ => self.not_a_member(receiver, name),
                        }
                    }
                    // A class derived from Error has its members:
                    // `Message` and `Inner`.
                    None if self.context.program.is_error_class(symbol) => {
                        let error = self.common.error;
                        match self.library_member(error, text, arguments) {
                            Some(LibraryMember::Property(ty)) => Member::Value(ty),
                            Some(LibraryMember::Method(callee)) => Member::Method(callee),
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
            Some(LibraryMember::Property(ty)) => Member::Value(ty),
            Some(LibraryMember::Method(callee)) => Member::Method(callee),
            None => match self.get(receiver) {
                Type::Nullable(inner) => {
                    self.may_be_null(object, receiver);
                    self.member_of(inner, object, name, arguments)
                }
                _ => self.not_a_member(receiver, name),
            },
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
                .tables
                .functions
                .get(&member)
                .is_some_and(|(_, function)| function.is_static),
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
            self.no_object(
                name,
                format!("`{text}` is static: it belongs to the class, not to an object"),
                format!("this is reached through {}", a(&class)),
                &format!(
                    "use it through the class: `{}.{text}`",
                    self.name_of(
                        self.context
                            .program
                            .symbol(member)
                            .parent
                            .expect("a member")
                    )
                ),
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

    /// `Color.FromInt(n)`, which every enum has: the value numbered `n`,
    /// or an Error when no value has that number (spec chapter 6).
    fn enum_from_int(&mut self, enumeration: TypeId) -> Callee {
        let pair = self.intern(Type::Tuple(vec![enumeration, self.common.error]));
        let result = self.context.program.types.result(pair);
        Callee::new("FromInt", vec![self.common.int], result)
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
        }
        self.declared_member(member, &Bindings::new())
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
