//! The members of a class or a struct: fields, properties, indexers,
//! methods, constructors and constants.
//!
//! Entry point: `member`, called by `class` for each line of the body. The
//! word after the modifiers says what comes: `function`, `new`, `const`,
//! `this` (an indexer), or a name. A name starts a field or a property, and
//! only what follows the type tells them apart: `{` or `=>` makes a
//! property. The rules come from spec chapter 6.

use super::modifiers::{Allowed, Body, Modifiers};
use super::{Parser, LIBRARY_BODY};
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Keyword, TokenKind};

impl<'source> Parser<'source> {
    /// member = modifiers ( field | property | indexer | method
    ///                    | constructor | const )
    pub(super) fn member(&mut self) -> Option<Member> {
        let start = self.peek().span;
        let modifiers = self.modifiers();
        match self.peek_kind() {
            TokenKind::Keyword(Keyword::Function) => {
                self.check_modifiers(
                    &modifiers,
                    Allowed {
                        what: "a method",
                        visibility: true,
                        is_static: true,
                        is_abstract: true,
                        is_override: true,
                        ..Allowed::NOTHING
                    },
                );
                let body = if modifiers.is_abstract.is_some() {
                    Body::Forbidden("an abstract method has no body; derived classes provide it")
                } else {
                    self.method_body(
                        "a method needs a body in `{ }`; mark it `abstract` if derived classes provide it",
                    )
                };
                Some(Member::Method(self.function(&modifiers, start, body)))
            }
            TokenKind::Keyword(Keyword::New) => {
                Some(Member::Constructor(self.constructor(&modifiers, start)))
            }
            TokenKind::Keyword(Keyword::Const) => Some(Member::Const(self.constant(
                &modifiers,
                start,
                "a class constant",
            ))),
            TokenKind::Keyword(Keyword::This) => {
                Some(Member::Indexer(self.indexer(&modifiers, start)))
            }
            TokenKind::Identifier => Some(self.field_or_property(&modifiers, start)),
            _ => {
                self.expected(
                    "a field, a property, a method, a constructor or a constant",
                    "a class holds fields (`count: Int`), properties (`Count: Int { get; }`), methods (`function Area() Float { ... }`), a constructor (`new(...) { ... }`) and constants",
                );
                None
            }
        }
    }

    /// field = name ":" type [ "=" expression ]
    /// property = name ":" type ( accessors | "=>" expression )
    fn field_or_property(&mut self, modifiers: &Modifiers, start: Span) -> Member {
        let doc = self.take_doc(start);
        let name = self.name("a field name");
        let ty = if self.eat(TokenKind::Colon).is_some() {
            self.member_type()
        } else {
            self.expected(
                "`:` and the field's type",
                "a field always has a type: `count: Int` or `label: String = \"rect\"`",
            );
            self.error_type()
        };
        if matches!(self.peek_kind(), TokenKind::LeftBrace | TokenKind::Arrow) {
            self.check_modifiers(
                modifiers,
                Allowed {
                    what: "a property",
                    visibility: true,
                    is_static: true,
                    ..Allowed::NOTHING
                },
            );
            let body = self.property_body(true);
            let written = name.text(self.source).to_string();
            self.accessor_visibility(modifiers.visibility, false, &body, &format!("`{written}`"));
            return Member::Property(Property {
                doc,
                visibility: modifiers.visibility,
                is_static: modifiers.is_static.is_some(),
                name,
                ty,
                body,
                span: self.span_from(start),
            });
        }
        self.check_modifiers(
            modifiers,
            Allowed {
                what: "a field",
                visibility: true,
                is_static: true,
                is_readonly: true,
                ..Allowed::NOTHING
            },
        );
        let value = self.eat(TokenKind::Equal).map(|_| self.expression());
        Member::Field(Field {
            doc,
            visibility: modifiers.visibility,
            is_static: modifiers.is_static.is_some(),
            is_readonly: modifiers.is_readonly.is_some(),
            name,
            ty,
            value,
            span: self.span_from(start),
        })
    }

    /// The type of a field or a property. A `=>` can follow a property's
    /// type, as in `Pair: (String, Int) => ("a", 1)`, and inside a type
    /// `=>` makes a function type. So a type in parentheses is first read
    /// with function types allowed, as a field such as
    /// `onDone: (Int) => Int` needs; if what follows the `=>` is not a
    /// type, it is read again without them, and the `=>` is the property's.
    fn member_type(&mut self) -> Type {
        if !self.at(TokenKind::LeftParen) {
            return self.ty();
        }
        let saved = (self.position, self.diagnostics.len(), self.recovering);
        self.recovering = false;
        let ty = self.ty();
        if self.diagnostics.len() == saved.1 {
            self.recovering = saved.2;
            return ty;
        }
        (self.position, self.recovering) = (saved.0, saved.2);
        self.diagnostics.truncate(saved.1);
        self.lambda_result()
    }

    /// indexer = "this" "[" parameter "]" ":" type ( accessors | "=>" expression )
    fn indexer(&mut self, modifiers: &Modifiers, start: Span) -> Indexer {
        self.check_modifiers(
            modifiers,
            Allowed {
                what: "an indexer",
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        let doc = self.take_doc(start);
        let keyword = self.advance().span;
        let parameter = match self.expect(
            TokenKind::LeftBracket,
            "`[`",
            "an indexer names its parameter in brackets: `this[index: Int]: T { get { ... } }`",
        ) {
            Some(open) => {
                let parameter = self.parameter();
                self.expect_close(open, TokenKind::RightBracket);
                parameter
            }
            None => Parameter {
                params: None,
                name: keyword,
                ty: Some(self.error_type()),
                span: keyword,
            },
        };
        let ty = if self.eat(TokenKind::Colon).is_some() {
            self.ty()
        } else {
            self.expected(
                "`:` and the type",
                "an indexer gives a value of one type: `this[index: Int]: String { ... }`",
            );
            self.error_type()
        };
        let body = self.property_body(true);
        self.accessor_visibility(modifiers.visibility, false, &body, "the indexer");
        // A library indexer has no body: Rust runs it.
        if let (PropertyBody::Accessors { get, set }, false) = (&body, self.library) {
            let auto = get
                .iter()
                .chain(set)
                .find(|accessor| accessor.body.is_none() && !self.library);
            if let Some(accessor) = auto {
                self.error(
                    Diagnostic::error(
                        "E0050",
                        "an indexer has no auto accessors",
                        accessor.keyword,
                        "there is no single value to store",
                    )
                    .with_help("give the accessor a body: `get { return items[index] }`"),
                );
            }
        }
        Indexer {
            doc,
            visibility: modifiers.visibility,
            keyword,
            parameter,
            ty,
            body,
            span: self.span_from(start),
        }
    }

    /// accessors = "{" { [ visibility ] ( "get" | "set" ) ( ";" | block ) } "}"
    ///           | "=>" expression
    ///
    /// `bodies` is false for a property of an interface, which only says
    /// what a class must provide. Auto accessors and accessors with a body
    /// do not mix: either the compiler stores the value, or your code does.
    pub(super) fn property_body(&mut self, bodies: bool) -> PropertyBody {
        if let Some(arrow) = self.eat(TokenKind::Arrow) {
            let value = self.expression();
            if !bodies {
                self.no_body(arrow.span.merge(value.span));
            }
            return PropertyBody::Expression(value);
        }
        let (mut get, mut set) = (None, None);
        let Some(open) = self.expect_open_brace("a property body") else {
            return PropertyBody::Accessors { get, set };
        };
        while !self.at_block_end(open) {
            let before = self.position;
            let start = self.peek().span;
            let modifiers = self.modifiers();
            self.check_modifiers(
                &modifiers,
                Allowed {
                    what: "an accessor",
                    visibility: true,
                    ..Allowed::NOTHING
                },
            );
            let is_get = match () {
                _ if self.at_word("get") => true,
                _ if self.at_word("set") => false,
                _ => {
                    self.expected(
                        "`get` or `set`",
                        "a property lists its accessors: `{ get; set; }` or `{ get { return ... } }`",
                    );
                    self.end_of_statement();
                    self.ensure_progress(before);
                    continue;
                }
            };
            let keyword = self.advance().span;
            let body = self.at(TokenKind::LeftBrace).then(|| self.block());
            if let Some(body) = body.as_ref().filter(|_| !bodies) {
                self.no_body(body.span);
            }
            let slot = if is_get { &mut get } else { &mut set };
            if slot.is_some() {
                let word = keyword.text(self.source);
                self.error(
                    Diagnostic::error(
                        "E0050",
                        format!("`{word}` is written twice"),
                        start.merge(keyword),
                        "a property has one of each accessor at most",
                    )
                    .with_help(format!("remove the second `{word}`")),
                );
            }
            *slot = Some(Accessor {
                visibility: modifiers.visibility,
                keyword,
                body,
            });
            self.end_of_statement();
            self.ensure_progress(before);
        }
        if let (Some(get), Some(set)) = (&get, &set) {
            if get.body.is_some() != set.body.is_some() {
                self.error(
                    Diagnostic::error(
                        "E0050",
                        "a property mixes an auto accessor with one that has a body",
                        get.keyword.merge(set.keyword),
                        "either both accessors have a body, or neither",
                    )
                    .with_help("write `{ get; set; }`, or give both a body"),
                );
            }
        }
        PropertyBody::Accessors { get, set }
    }

    /// E0070: an accessor with a visibility of its own must be less
    /// visible than its property, as in C#: `public Name { get; private
    /// set; }`. One as visible as the property, or more, says nothing new,
    /// or opens what the property keeps closed. `protected` and `internal`
    /// open to different code, so neither is narrower than the other.
    ///
    /// A property with no visibility is private in a class, and public in
    /// an interface (`in_interface`).
    pub(super) fn accessor_visibility(
        &mut self,
        property: Option<Visibility>,
        in_interface: bool,
        body: &PropertyBody,
        name: &str,
    ) {
        let PropertyBody::Accessors { get, set } = body else {
            return;
        };
        let rank = |kind: VisibilityKind| match kind {
            VisibilityKind::Private => 0,
            VisibilityKind::Protected | VisibilityKind::Internal => 1,
            VisibilityKind::Public => 2,
        };
        let own = match (property.map(|written| written.kind), in_interface) {
            (Some(kind), _) => kind,
            (None, true) => VisibilityKind::Public,
            (None, false) => VisibilityKind::Private,
        };
        for accessor in get.iter().chain(set) {
            let Some(written) = accessor.visibility else {
                continue;
            };
            if rank(written.kind) < rank(own) {
                continue;
            }
            let (word, keyword) = (
                written.span.text(self.source),
                accessor.keyword.text(self.source),
            );
            let own_word = match own {
                VisibilityKind::Private => "private",
                VisibilityKind::Protected => "protected",
                VisibilityKind::Internal => "internal",
                VisibilityKind::Public => "public",
            };
            self.error(
                Diagnostic::error(
                    "E0070",
                    format!("`{word} {keyword}` is not less visible than {name}"),
                    written.span,
                    format!("{name} is {own_word}"),
                )
                .with_help(format!(
                    "an accessor's own visibility must be narrower than its property's; remove `{word}`, or make the property more visible"
                )),
            );
        }
    }

    /// E0050: code in a property of an interface.
    fn no_body(&mut self, span: Span) {
        self.error(
            Diagnostic::error(
                "E0050",
                "an interface property has no body",
                span,
                "the classes that implement the interface provide it",
            )
            .with_help("write only the accessors: `Count: Int { get; }`"),
        );
    }

    /// constructor = "new" parameters [ "throws" ] block
    fn constructor(&mut self, modifiers: &Modifiers, start: Span) -> Constructor {
        self.check_modifiers(
            modifiers,
            Allowed {
                what: "a constructor",
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        let doc = self.take_doc(start);
        self.advance();
        let parameters = self.parameters();
        self.constructor_result();
        let throws = self
            .eat(TokenKind::Keyword(Keyword::Throws))
            .map(|token| token.span);
        // A constructor of the library is a promise, like a method there:
        // its body is empty, and bazz-vm builds the object.
        let body = if self.library {
            if self.at(TokenKind::LeftBrace) {
                self.expected("end of line", LIBRARY_BODY);
                self.block();
            }
            Block {
                statements: Vec::new(),
                span: self.span_from(start),
            }
        } else {
            self.block()
        };
        Constructor {
            doc,
            visibility: modifiers.visibility,
            parameters,
            throws,
            body,
            span: self.span_from(start),
        }
    }

    /// A constructor has no result: it builds its object, or it throws.
    /// A type written after its parameters, such as the `Error` a
    /// constructor that could fail once returned, is E0050 with that fix;
    /// the type is read and dropped, so the body still parses.
    fn constructor_result(&mut self) {
        let ended = matches!(
            self.peek_kind(),
            TokenKind::Semicolon { .. } | TokenKind::RightBrace
        );
        if matches!(
            self.peek_kind(),
            TokenKind::LeftBrace | TokenKind::Keyword(Keyword::Throws)
        ) || (self.library && ended)
        {
            return;
        }
        self.expected(
            "`{` or `throws`",
            "a constructor has no result; one that can fail is marked `throws` and throws: `new(path: String) throws { ... }`",
        );
        self.ty();
    }
}

impl Parser<'_> {
    /// Whether a method that is not abstract needs a body. In a library
    /// declaration file none has one: the signature and its doc comment
    /// are the declaration, and bazz-vm implements it (spec chapter 13,
    /// "How the library is declared").
    pub(super) fn method_body(&self, help: &'static str) -> Body {
        if self.library {
            Body::Forbidden(LIBRARY_BODY)
        } else {
            Body::Required(help)
        }
    }
}
