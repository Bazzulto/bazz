//! Declarations: a whole file, classes, structs, interfaces, enums,
//! functions and constants.
//!
//! Entry point: `file`, called by `parse`. From there `item` decides, by the
//! keyword after the modifiers, which declaration comes next. Anything that
//! is not a declaration is a statement (`statements.rs`). What a class
//! holds is in `members.rs`, and enums are in `enums.rs`. The rules come from spec chapters 4, 6, 7
//! and 11.

use super::modifiers::{Allowed, Body, Modifiers};
use super::Parser;
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Keyword, TokenKind};

impl<'source> Parser<'source> {
    /// file = [ "namespace" path ";" ] { import } { item }
    ///
    /// The imports come first, so a reader finds every name a file brings
    /// in at its top (spec chapter 11). An import after other code is
    /// E0054; it is still kept, so the checker can resolve names normally.
    pub(super) fn file(&mut self) -> File {
        let mut namespace = None;
        let mut items = Vec::new();
        // Where the code after the imports starts, once it has started.
        let mut code_start: Option<Span> = None;
        loop {
            self.skip_semicolons();
            match self.peek_kind() {
                TokenKind::EndOfFile => break,
                TokenKind::Keyword(Keyword::Namespace) => {
                    let first = namespace.is_none() && items.is_empty();
                    let line = self.namespace_line(first);
                    if first {
                        namespace = Some(line);
                    }
                }
                // A `}` with no `{` to close. `synchronize` stops in front of
                // a `}`, so the loop has to step over it itself.
                TokenKind::RightBrace => {
                    self.expected(
                        "a declaration or a statement",
                        "this `}` has no `{` to close; remove it",
                    );
                    self.advance();
                    self.recovering = false;
                }
                _ => {
                    let before = self.position;
                    let item = self.item();
                    let is_import = matches!(
                        item,
                        Item::Statement(Statement {
                            kind: StatementKind::Import(_),
                            ..
                        })
                    );
                    match (is_import, code_start) {
                        (true, Some(code)) => self.late_import(&item, code),
                        (false, None) => code_start = Some(item_span(&item)),
                        _ => {}
                    }
                    items.push(item);
                    self.ensure_progress(before);
                }
            }
        }
        File {
            namespace,
            items,
            span: Span::new(0, self.source.len()),
        }
    }

    /// The `namespace` line. Only the first item of a file may be one
    /// (spec chapter 11); any other is E0051, but is still read so the rest
    /// of the file parses normally.
    fn namespace_line(&mut self, first: bool) -> Path {
        let keyword = self.advance().span;
        let path = self.path("a namespace name");
        if !first {
            let span = keyword.merge(path.span);
            self.error(
                Diagnostic::error(
                    "E0051",
                    "the `namespace` line must come before any other code",
                    span,
                    "this comes after other code",
                )
                .with_help(
                    "a file has one `namespace` line, at the top; move it there or remove it",
                ),
            );
        }
        self.end_of_statement();
        path
    }

    /// E0054: an import at the top level after the code started at `code`.
    fn late_import(&mut self, import: &Item, code: Span) {
        let line = code.start_position(self.source).line;
        self.error(
            Diagnostic::error(
                "E0054",
                "an import comes after other code",
                item_span(import),
                format!("the code starts on line {line}"),
            )
            .with_help("move it up, next to the other imports at the top of the file; or, to use it in one place, put it inside that block"),
        );
    }

    /// item = modifiers ( class | struct | interface | enum | function
    ///                  | const ) | statement
    fn item(&mut self) -> Item {
        let start = self.peek().span;
        let modifiers = self.modifiers();
        // `open enum`: only the library can promise that an enum will grow
        // (spec chapter 13), so the word means something only there.
        let is_open = self.library
            && self.at_word("open")
            && self.peek_at(1).kind == TokenKind::Keyword(Keyword::Enum);
        if is_open {
            self.advance();
        }
        let item = match self.peek_kind() {
            TokenKind::Keyword(Keyword::Class) => Item::Class(self.class(modifiers, start, false)),
            TokenKind::Keyword(Keyword::Struct) => Item::Class(self.class(modifiers, start, true)),
            TokenKind::Keyword(Keyword::Enum) => {
                Item::Enum(self.enum_declaration(modifiers, start, is_open))
            }
            TokenKind::Keyword(Keyword::Interface) => {
                Item::Interface(self.interface(modifiers, start))
            }
            TokenKind::Keyword(Keyword::Function) => {
                self.check_modifiers(
                    &modifiers,
                    Allowed {
                        what: "a top-level function",
                        visibility: true,
                        ..Allowed::NOTHING
                    },
                );
                Item::Function(self.function(
                    &modifiers,
                    start,
                    Body::Required("a function needs a body in `{ }`"),
                ))
            }
            TokenKind::Keyword(Keyword::Const) => {
                let constant = self.constant(&modifiers, start, "a top-level constant");
                let span = constant.span;
                Item::Statement(Statement {
                    kind: StatementKind::Const(constant),
                    span,
                })
            }
            _ => {
                self.check_modifiers(&modifiers, Allowed::NOTHING);
                return Item::Statement(self.statement());
            }
        };
        self.end_of_statement();
        item
    }

    /// class = modifiers ( "class" | "struct" ) name [ type-parameters ]
    ///         [ bases ] { constraint } "{" { member } "}"
    ///
    /// A struct is written like a class (spec chapter 6, "Structs"), so one
    /// function reads both. A struct cannot be abstract: nothing derives
    /// from it, so nothing could provide what it leaves out.
    fn class(&mut self, modifiers: Modifiers, start: Span, is_struct: bool) -> Class {
        self.check_modifiers(
            &modifiers,
            Allowed {
                what: if is_struct { "a struct" } else { "a class" },
                visibility: true,
                is_abstract: !is_struct,
                ..Allowed::NOTHING
            },
        );
        let doc = self.take_doc(start);
        self.advance();
        let name = self.name("a class name");
        let type_parameters = self.type_parameters();
        let bases = self.bases();
        let constraints = self.constraints();
        let mut members = Vec::new();
        if let Some(open) = self.expect_open_brace("a class body") {
            while !self.at_block_end(open) {
                let before = self.position;
                if let Some(member) = self.member() {
                    members.push(member);
                }
                self.end_of_statement();
                self.ensure_progress(before);
            }
        }
        Class {
            doc,
            visibility: modifiers.visibility,
            is_abstract: modifiers.is_abstract.is_some() && !is_struct,
            is_struct,
            name,
            type_parameters,
            bases,
            constraints,
            members,
            span: self.span_from(start),
        }
    }

    /// const = "const" name [ ":" type ] "=" expression
    pub(super) fn constant(
        &mut self,
        modifiers: &Modifiers,
        start: Span,
        what: &'static str,
    ) -> Const {
        self.check_modifiers(
            modifiers,
            Allowed {
                what,
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        let doc = self.take_doc(start);
        self.advance();
        let name = self.name("a constant name");
        let ty = self.eat(TokenKind::Colon).map(|_| self.ty());
        let value = if self.eat(TokenKind::Equal).is_some() {
            self.expression()
        } else {
            self.expected(
                "`=` and the constant's value",
                "a constant gets its value where it is declared: `const MAX = 3`",
            );
            self.error_expression()
        };
        Const {
            doc,
            visibility: modifiers.visibility,
            name,
            ty,
            value,
            span: self.span_from(start),
        }
    }

    /// interface = modifiers "interface" name [ type-parameters ] [ bases ]
    ///             { constraint } "{" { signature | property } "}"
    /// signature = [ visibility ] [ "static" ] "function" name ...
    fn interface(&mut self, modifiers: Modifiers, start: Span) -> Interface {
        self.check_modifiers(
            &modifiers,
            Allowed {
                what: "an interface",
                visibility: true,
                ..Allowed::NOTHING
            },
        );
        let doc = self.take_doc(start);
        self.advance();
        let name = self.name("an interface name");
        let type_parameters = self.type_parameters();
        let bases = self.bases();
        let constraints = self.constraints();
        let (mut methods, mut properties) = (Vec::new(), Vec::new());
        if let Some(open) = self.expect_open_brace("an interface body") {
            while !self.at_block_end(open) {
                let before = self.position;
                let member_start = self.peek().span;
                let member_modifiers = self.modifiers();
                let what = match self.peek_kind() {
                    TokenKind::Keyword(Keyword::Function) => "an interface method",
                    TokenKind::Identifier => "an interface property",
                    _ => {
                        self.expected(
                            "a method signature or a property",
                            "an interface lists signatures only, such as `function Area() Float` or `Count: Int { get; }`",
                        );
                        self.end_of_statement();
                        self.ensure_progress(before);
                        continue;
                    }
                };
                // A static method is a promise about the class itself, such
                // as `static function Parse(text: String) T throws` (spec
                // chapter 6, "Static methods in interfaces").
                self.check_modifiers(
                    &member_modifiers,
                    Allowed {
                        what,
                        visibility: true,
                        is_static: what == "an interface method",
                        ..Allowed::NOTHING
                    },
                );
                self.check_interface_method_visibility(
                    modifiers.visibility,
                    member_modifiers.visibility,
                );
                if what == "an interface method" {
                    methods.push(self.function(
                        &member_modifiers,
                        member_start,
                        Body::Forbidden("interface methods have no body; the classes that implement the interface provide it"),
                    ));
                } else {
                    properties.push(self.interface_property(&member_modifiers, member_start));
                }
                self.end_of_statement();
                self.ensure_progress(before);
            }
        }
        Interface {
            doc,
            visibility: modifiers.visibility,
            name,
            type_parameters,
            bases,
            constraints,
            methods,
            properties,
            span: self.span_from(start),
        }
    }

    /// interface-property = name ":" type "{" { ( "get" | "set" ) ";" } "}"
    fn interface_property(&mut self, modifiers: &Modifiers, start: Span) -> Property {
        let doc = self.take_doc(start);
        let name = self.name("a property name");
        let ty = if self.eat(TokenKind::Colon).is_some() {
            self.ty()
        } else {
            self.expected(
                "`:` and the type",
                "a property has a type: `Count: Int { get; }`",
            );
            self.error_type()
        };
        let body = self.property_body(false);
        let written = name.text(self.source).to_string();
        self.accessor_visibility(modifiers.visibility, true, &body, &format!("`{written}`"));
        Property {
            doc,
            visibility: modifiers.visibility,
            is_static: false,
            name,
            ty,
            body,
            span: self.span_from(start),
        }
    }

    /// An interface method is public, or `internal` when marked (spec
    /// chapter 6). `public` is allowed but says nothing new (W0008);
    /// `private` and `protected` have no meaning there (E0053): nobody
    /// could call a private signature, and nothing derives from a method.
    ///
    /// `internal` says nothing new either when the interface itself is
    /// internal, as a top-level declaration is without a modifier (spec
    /// chapter 11): nobody outside the namespace sees the method anyway
    /// (W0009).
    fn check_interface_method_visibility(
        &mut self,
        interface: Option<Visibility>,
        visibility: Option<Visibility>,
    ) {
        let Some(visibility) = visibility else {
            return;
        };
        let interface_is_internal =
            interface.is_none_or(|interface| interface.kind == VisibilityKind::Internal);
        match visibility.kind {
            VisibilityKind::Internal if interface_is_internal => self.error(
                Diagnostic::warning(
                    "W0009",
                    "`internal` on a method of an internal interface is redundant",
                    visibility.span,
                    "the interface is already visible only in its namespace",
                )
                .with_help("remove `internal`, or make the interface `public`"),
            ),
            VisibilityKind::Internal => {}
            VisibilityKind::Public => self.error(
                Diagnostic::warning(
                    "W0008",
                    "`public` on an interface method is redundant",
                    visibility.span,
                    "interface methods are already public",
                )
                .with_help("remove `public`"),
            ),
            VisibilityKind::Private | VisibilityKind::Protected => self.modifier_error(
                visibility.span,
                "an interface method",
                "interface methods are public, or `internal` when marked",
            ),
        }
    }

    /// bases = ":" type-list
    ///
    /// What a class derives from and implements, or the interfaces an
    /// interface extends. Which is which is the checker's question.
    fn bases(&mut self) -> Vec<Type> {
        if self.eat(TokenKind::Colon).is_some() {
            self.type_list()
        } else {
            Vec::new()
        }
    }

    /// type-list = type { "," type }
    ///
    /// The list after `:` in bases and constraints. It has no closing
    /// bracket, so a comma with nothing after it is found by what follows:
    /// a token that cannot start a type, or the next `where`.
    fn type_list(&mut self) -> Vec<Type> {
        let mut types = vec![self.ty()];
        while let Some(comma) = self.eat(TokenKind::Comma) {
            let starts_type = matches!(
                self.peek_kind(),
                TokenKind::Identifier | TokenKind::LeftParen
            );
            let ended = !starts_type || self.at_word("where");
            if self.trailing_comma(comma, ended) {
                break;
            }
            types.push(self.ty());
        }
        types
    }

    /// { constraint }: every `where` after a signature or a class header.
    fn constraints(&mut self) -> Vec<Constraint> {
        let mut constraints = Vec::new();
        while self.at_word("where") {
            constraints.push(self.constraint());
        }
        constraints
    }

    /// function = "function" name [ type-parameters ] parameters [ type ]
    ///            [ "throws" ] { constraint } [ block ]
    pub(super) fn function(
        &mut self,
        modifiers: &Modifiers,
        start: Span,
        body_rule: Body,
    ) -> Function {
        let doc = self.take_doc(start);
        self.advance();
        let name = self.name("a function name");
        let type_parameters = self.type_parameters();
        let parameters = self.parameters();

        // The result type starts right after `)`. Anything that can follow a
        // signature means there is none: a body, the end of the line, or
        // `where`. A `:` is a common habit from other languages.
        let result = match self.peek_kind() {
            TokenKind::LeftBrace
            | TokenKind::Semicolon { .. }
            | TokenKind::RightBrace
            | TokenKind::Keyword(Keyword::Throws)
            | TokenKind::EndOfFile => None,
            _ if self.at_word("where") => None,
            TokenKind::Colon => {
                self.expected(
                    "the return type",
                    "the return type comes right after `)`, with no colon: `function Area() Float`",
                );
                self.advance();
                Some(self.ty())
            }
            _ => Some(self.ty()),
        };

        let throws = self
            .eat(TokenKind::Keyword(Keyword::Throws))
            .map(|token| token.span);
        let constraints = self.constraints();

        let body = match body_rule {
            Body::Required(help) => {
                if self.at(TokenKind::LeftBrace) {
                    Some(self.block())
                } else {
                    self.expected("`{`", help);
                    None
                }
            }
            Body::Forbidden(help) => {
                if self.at(TokenKind::LeftBrace) {
                    self.expected("end of line", help);
                    // Read the body anyway, so the parser does not mistake
                    // its statements for members.
                    self.block();
                }
                None
            }
        };

        Function {
            doc,
            visibility: modifiers.visibility,
            is_static: modifiers.is_static.is_some(),
            is_abstract: modifiers.is_abstract.is_some(),
            is_override: modifiers.is_override.is_some(),
            name,
            type_parameters,
            parameters,
            result,
            throws,
            constraints,
            body,
            span: self.span_from(start),
        }
    }

    /// constraint = "where" name ":" type-list
    fn constraint(&mut self) -> Constraint {
        let start = self.advance().span;
        let parameter = self.name("a type parameter");
        let mut interfaces = Vec::new();
        if self.eat(TokenKind::Colon).is_some() {
            interfaces = self.type_list();
        } else {
            self.expected(
                "`:`",
                "a constraint names the interfaces a type parameter needs: `where T : IComparable<T>`",
            );
        }
        Constraint {
            parameter,
            interfaces,
            span: self.span_from(start),
        }
    }

    /// type-parameters = "<" name { "," name } ">"
    fn type_parameters(&mut self) -> Vec<Span> {
        if !self.at(TokenKind::Less) {
            return Vec::new();
        }
        let open = self.advance();
        let names = self.comma_list(open, TokenKind::Greater, |parser| {
            parser.name("a type parameter")
        });
        if names.is_empty() {
            self.empty_list_error(open, "a type parameter");
        }
        names
    }

    /// parameters = "(" [ name ":" type { "," name ":" type } ] ")"
    pub(super) fn parameters(&mut self) -> Vec<Parameter> {
        let Some(open) = self.expect(
            TokenKind::LeftParen,
            "`(`",
            "the parameters go in parentheses, even when there are none: `()`",
        ) else {
            return Vec::new();
        };
        let parameters = self.comma_list(open, TokenKind::RightParen, Parser::parameter);
        // `params` collects the arguments left over, so only the last
        // parameter can have it, and so only one.
        let last = parameters.len().saturating_sub(1);
        for parameter in &parameters[..last] {
            if let Some(span) = parameter.params {
                self.error(
                    Diagnostic::error(
                        "E0053",
                        "`params` does not apply to a parameter that is not the last",
                        span,
                        "`params` collects the arguments left over, after every other parameter",
                    )
                    .with_help("move this parameter to the end, or remove `params`"),
                );
            }
        }
        parameters
    }

    /// parameter = [ "params" ] name ":" type
    pub(super) fn parameter(&mut self) -> Parameter {
        let start = self.peek().span;
        // `params` is a contextual keyword: a modifier only when a
        // parameter name follows it, so it stays a valid name.
        let params = (self.at_word("params") && self.peek_at(1).kind == TokenKind::Identifier)
            .then(|| self.advance().span);
        let name = self.name("a parameter name");
        let ty = if self.eat(TokenKind::Colon).is_some() {
            self.ty()
        } else {
            self.expected(
                "`:` and the parameter's type",
                "function parameters always have a type: `x: Int`",
            );
            self.error_type()
        };
        Parameter {
            params,
            name,
            ty: Some(ty),
            span: self.span_from(start),
        }
    }
}

/// The span of a top-level item, whatever kind it is.
fn item_span(item: &Item) -> Span {
    match item {
        Item::Function(function) => function.span,
        Item::Class(class) => class.span,
        Item::Interface(interface) => interface.span,
        Item::Enum(declaration) => declaration.span,
        Item::Statement(statement) => statement.span,
    }
}
