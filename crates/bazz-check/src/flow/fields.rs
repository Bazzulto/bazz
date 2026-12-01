//! The fields of an object being built: a constructor must give a value
//! to every field with no initial value, on every path where it makes the
//! object (spec chapter 4, "Assign before you read", and chapter 6,
//! "Object initializers").
//!
//! Entry points: `Flow::constructors`, which works out what each
//! constructor can leave unset, and the places that use it:
//! `Flow::new_object` and `Flow::base_call` / `Flow::implicit_base`
//! (E0013), and `Flow::initializer` (E0068). An auto property,
//! `Age: Int { get; set; }`, counts as a field: its value is a hidden
//! field with no initial value.
//!
//! A constructor is walked like any body, with its own fields in the
//! `unassigned` set from the start. `x = ...` and `this.x = ...` take a
//! field out. The states where the object is made are collected in
//! `Frame::ends`: the closing `}`, a `return` with no value, and, in a
//! constructor that can fail, a `return` of a value that may be `null`.
//! `return new Error(...)` makes no object, nor does `.Try()` when it
//! returns, nor an exception, so those paths do not count. A field still
//! in `unassigned` at one of those ends can be left unset.
//!
//! Why check at `new`, and not at the constructor? Because a constructor
//! that leaves a field to an object initializer is fine:
//! `new Circle { radius = 2.0 }` sets it. Only the code that makes the
//! object knows whether something sets the field after the constructor.
//! A field of a base class is the base constructor's to set, as for E0068,
//! so `new` looks at the fields the class declares itself, and the base
//! constructor that runs (the one `base(...)` chose, or the one that takes
//! nothing) is checked against the fields of the base.

use bazz_syntax::ast::{self, Expression, Member, ObjectField};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{FileId, SymbolId};
use crate::types::Type;

use super::{Flow, Frame};

impl<'a> Flow<'a> {
    /// Walks every constructor of every class once, to fill
    /// `leaves_unset`. Runs quietly, before the rest of the walk.
    pub(super) fn constructors(&mut self) {
        let classes: Vec<_> = self.classes.iter().map(|(&s, &c)| (s, c)).collect();
        for (symbol, (file, class)) in classes {
            self.file = file;
            self.class = Some(symbol);
            let constructors = class.members.iter().filter_map(|member| match member {
                Member::Constructor(constructor) => Some(constructor),
                _ => None,
            });
            for (position, constructor) in constructors.enumerate() {
                self.constructor(Some(symbol), class, position, constructor);
            }
        }
        self.class = None;
    }

    /// The fields of `class`, declared in `file`, with no initial value,
    /// in source order. An auto property, `Age: Int { get; set; }`, counts
    /// as one: the compiler keeps its value in a hidden field, which has no
    /// initial value either.
    fn own_fields(&self, file: FileId, class: &ast::Class) -> Vec<(String, SymbolId)> {
        let source = &self.files[file].source;
        let name = |span: Span| {
            let symbol = *self.program.resolutions.get(&(file, span))?;
            Some((span.text(source).to_string(), symbol))
        };
        class
            .members
            .iter()
            .filter_map(|member| match member {
                Member::Field(field) if !field.is_static && field.value.is_none() => {
                    name(field.name)
                }
                Member::Property(property) if !property.is_static && is_auto(&property.body) => {
                    name(property.name)
                }
                _ => None,
            })
            .collect()
    }

    /// A constructor body. It returns nothing, so E0078 never applies; what
    /// matters is which fields it can leave unset.
    pub(super) fn constructor(
        &mut self,
        symbol: Option<SymbolId>,
        class: &ast::Class,
        position: usize,
        constructor: &ast::Constructor,
    ) {
        let fields = self.own_fields(self.file, class);
        let name = format!("the constructor of {}", self.text(class.name));
        let frame = Frame {
            fields: fields.clone(),
            is_constructor: true,
            ..Frame::new(name, None)
        };
        // The fields go in with what every body starts with.
        self.state = self.fresh();
        self.state
            .unassigned
            .extend(fields.iter().map(|&(_, field)| field));
        self.frames.push(frame);
        self.block(&constructor.body);
        self.end(&constructor.body);
        let frame = self.frames.pop().expect("the frame pushed");
        if !frame.base_called {
            let source = &self.files[self.file].source;
            let start = constructor.span.start;
            let at = source[start..constructor.span.end]
                .find("new")
                .map_or(start, |at| start + at);
            self.implicit_base(Span::new(at, at + 3));
        }
        let unset = fields
            .iter()
            .map(|&(_, field)| field)
            .filter(|field| frame.ends.iter().any(|end| end.unassigned.contains(field)))
            .collect();
        if let Some(symbol) = symbol {
            self.leaves_unset.insert((symbol, position), unset);
        }
    }

    /// Does this `return` end a constructor with the object made? Only a
    /// constructor collects its ends. In one that can fail, `return null`
    /// does, and so may a value of type `Error?`; a plain `Error` does not.
    pub(super) fn makes_object(&self, values: &[Expression]) -> bool {
        let frame = self.frames.last().expect("a frame");
        if !frame.is_constructor {
            return false;
        }
        match values {
            [] => true,
            [value] => matches!(
                self.type_of(value.span),
                Some(Type::Null | Type::Nullable(_))
            ),
            _ => false,
        }
    }

    /// The class a written type names, when it is a class of the program.
    fn class_named(&self, ty: &ast::Type) -> Option<(SymbolId, FileId, &'a ast::Class)> {
        let written = self.written(ty)?;
        match self.program.types.get(written) {
            Type::Class { symbol, .. } => {
                let &(file, class) = self.classes.get(symbol)?;
                Some((*symbol, file, class))
            }
            _ => None,
        }
    }

    /// The names of the fields a constructor can leave unset. A class that
    /// declares no constructor has one that takes nothing and sets nothing.
    fn unset_by(
        &self,
        (symbol, file, class): (SymbolId, FileId, &ast::Class),
        position: Option<usize>,
    ) -> Vec<String> {
        let declares = class
            .members
            .iter()
            .any(|member| matches!(member, Member::Constructor(_)));
        let fields = self.own_fields(file, class);
        match (declares, position) {
            (false, _) => fields.into_iter().map(|(name, _)| name).collect(),
            (true, Some(position)) => {
                let unset = self.leaves_unset.get(&(symbol, position));
                fields
                    .into_iter()
                    .filter(|(_, field)| unset.is_some_and(|unset| unset.contains(field)))
                    .map(|(name, _)| name)
                    .collect()
            }
            (true, None) => Vec::new(),
        }
    }

    /// E0013: `new T(...)`, with no initializer after it, where the
    /// constructor it runs can end with a field of `T` unset. An abstract
    /// class has no constructor to run (E0047, phase C).
    pub(super) fn new_object(&mut self, ty: &ast::Type, arguments: &[Expression], span: Span) {
        let Some(named) = self.class_named(ty) else {
            return;
        };
        let (symbol, _, class) = named;
        if class.is_abstract {
            return;
        }
        let position = self
            .program
            .constructor_calls
            .get(&(self.file, span))
            .copied();
        let unset = self.unset_by(named, position);
        let Some(first) = unset.first() else {
            return;
        };
        let shown = self.text(ty.span);
        let call = match arguments.is_empty() {
            true => format!("new {shown}()"),
            false => format!("new {shown}(...)"),
        };
        let names = listed(&unset);
        let class_name = &self.program.symbol(symbol).name;
        let declares = class
            .members
            .iter()
            .any(|member| matches!(member, Member::Constructor(_)));
        let (it, it_is) = (them(&unset), are(&unset));
        let first_fix = match declares {
            true => format!("set {names} on every path through the constructor"),
            false => format!("write a constructor that sets {it}"),
        };
        let declared = self.declared_value(named, &unset, it, it_is);
        let help = match arguments.is_empty() {
            true => {
                format!("{first_fix}{declared}, or list {it}: `new {shown} {{ {first} = ... }}`")
            }
            false => format!("{first_fix}{declared}"),
        };
        let label = match declares {
            true => format!(
                "the constructor of {class_name} can end before it sets {}",
                them(&unset)
            ),
            false => format!(
                "{class_name} has no constructor, so nothing sets {}",
                them(&unset)
            ),
        };
        self.report(
            Diagnostic::error(
                "E0013",
                format!("`{call}` can leave {names} without a value"),
                ty.span,
                label,
            )
            .with_help(help),
        );
    }

    /// The base class of the class being walked, when it is a class of
    /// the program: a library base, such as `Error`, sets its own fields.
    fn program_base(&self) -> Option<(SymbolId, FileId, &'a ast::Class)> {
        let class = self.class?;
        let base = self.program.class_info(class)?.base?;
        let &(file, node) = self.classes.get(&base)?;
        Some((base, file, node))
    }

    /// E0013: `base(...)`, whose chosen constructor can end with a field
    /// of the base class unset. The derived constructor cannot set it for
    /// the base: it is the base constructor's to set.
    pub(super) fn base_call(&mut self, span: Span) {
        if let Some(frame) = self.frames.last_mut() {
            frame.base_called = true;
        }
        let Some(base) = self.program_base() else {
            return;
        };
        let position = self
            .program
            .constructor_calls
            .get(&(self.file, span))
            .copied();
        let unset = self.unset_by(base, position);
        if unset.is_empty() {
            return;
        }
        let names = listed(&unset);
        let base_name = &self.program.symbol(base.0).name;
        self.report(
            Diagnostic::error(
                "E0013",
                format!("`base(...)` can leave {names} without a value"),
                span,
                format!(
                    "the constructor of {base_name} can end before it sets {}",
                    them(&unset)
                ),
            )
            .with_help(format!(
                "set {names} on every path through that constructor of {base_name}{}",
                self.declared_value(base, &unset, them(&unset), are(&unset))
            )),
        );
    }

    /// E0013: a constructor with no `base(...)`, or a class with no
    /// constructor, runs the base constructor that takes nothing. It must
    /// not leave a field of the base unset either. `at` is the word `new`
    /// of the constructor, or the name of the class.
    pub(super) fn implicit_base(&mut self, at: Span) {
        let Some(base) = self.program_base() else {
            return;
        };
        let (_, _, node) = base;
        let constructors: Vec<&ast::Constructor> = node
            .members
            .iter()
            .filter_map(|member| match member {
                Member::Constructor(constructor) => Some(constructor),
                _ => None,
            })
            .collect();
        let position = constructors
            .iter()
            .position(|constructor| constructor.parameters.is_empty());
        // No constructor that takes nothing: `base(...)` is required, and
        // its absence is E0059 (phase C).
        if !constructors.is_empty() && position.is_none() {
            return;
        }
        let unset = self.unset_by(base, position);
        if unset.is_empty() {
            return;
        }
        let names = listed(&unset);
        let base_name = &self.program.symbol(base.0).name;
        let (it, it_is) = (them(&unset), are(&unset));
        self.report(
            Diagnostic::error(
                "E0013",
                format!("the constructor of {base_name} that runs here can leave {names} without a value"),
                at,
                format!("with no `base(...)`, the constructor of {base_name} that takes nothing runs"),
            )
            .with_help(format!(
                "set {names} in that constructor on every path{}, or call a constructor of {base_name} that sets {it}: `base(...)`",
                self.declared_value(base, &unset, it, it_is)
            )),
        );
    }

    /// ", or give it a value where it is declared": a fix only when every
    /// name is a field. An auto property has no initial value to write.
    fn declared_value(
        &self,
        (_, file, class): (SymbolId, FileId, &ast::Class),
        names: &[String],
        it: &str,
        it_is: &str,
    ) -> String {
        let source = &self.files[file].source;
        let has_property = class.members.iter().any(|member| {
            matches!(member, Member::Property(property)
                if names.iter().any(|name| name == property.name.text(source)))
        });
        match has_property {
            true => String::new(),
            false => format!(", or give {it} a value where {it_is} declared"),
        }
    }

    /// E0068: the fields of the class that end up with no value: no initial
    /// value, not set on every path by the constructor that takes no
    /// arguments, and not listed.
    pub(super) fn initializer(&mut self, ty: &ast::Type, listed_fields: &[ObjectField]) {
        let Some(named) = self.class_named(ty) else {
            return;
        };
        let position = named
            .2
            .members
            .iter()
            .filter_map(|member| match member {
                Member::Constructor(constructor) => Some(constructor),
                _ => None,
            })
            .position(|constructor| constructor.parameters.is_empty());
        let unset: Vec<String> = self
            .unset_by(named, position)
            .into_iter()
            .filter(|name| {
                !listed_fields
                    .iter()
                    .any(|field| self.text(field.name) == name)
            })
            .collect();
        let Some(first) = unset.first() else {
            return;
        };
        let names = listed(&unset);
        let shown = self.text(ty.span);
        self.report(
            Diagnostic::error(
                "E0068",
                format!("`new {shown} {{ ... }}` leaves {names} without a value"),
                ty.span,
                format!(
                    "{} no initial value, and the constructor does not set {}",
                    if unset.len() == 1 {
                        "it has"
                    } else {
                        "they have"
                    },
                    them(&unset)
                ),
            )
            .with_help(format!(
                "list it, as in `new {shown} {{ {first} = ... }}`{}",
                self.declared_value(named, &unset, "it", "it is")
            )),
        );
    }
}

/// `{ get; }` or `{ get; set; }`: an accessor with no body keeps its value
/// itself. (Auto and computed accessors do not mix, so the `get` says.)
fn is_auto(body: &ast::PropertyBody) -> bool {
    matches!(body, ast::PropertyBody::Accessors { get: Some(get), .. } if get.body.is_none())
}

/// "`x`", "`x` and `y`", "`x`, `y` and `z`".
fn listed(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

fn them(names: &[String]) -> &'static str {
    if names.len() == 1 {
        "it"
    } else {
        "them"
    }
}

fn are(names: &[String]) -> &'static str {
    if names.len() == 1 {
        "it is"
    } else {
        "they are"
    }
}
