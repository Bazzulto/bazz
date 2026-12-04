//! The outline of a file: its classes, functions and their members, as
//! `textDocument/documentSymbol` lists them.

use bazz_syntax::ast::{Class, Enum, File, Function, Interface, Item, Member, StatementKind};
use bazz_syntax::span::Span;
use lsp_types::{DocumentSymbol, SymbolInformation, SymbolKind, Url};

use crate::text::LineIndex;

struct Builder<'a> {
    source: &'a str,
    lines: LineIndex<'a>,
}

impl Builder<'_> {
    fn symbol(
        &self,
        name: Span,
        whole: Span,
        kind: SymbolKind,
        children: Vec<DocumentSymbol>,
    ) -> DocumentSymbol {
        self.named(name.text(self.source), name, whole, kind, children)
    }

    #[allow(deprecated)] // `deprecated` is a required field of the LSP type
    fn named(
        &self,
        text: &str,
        name: Span,
        whole: Span,
        kind: SymbolKind,
        children: Vec<DocumentSymbol>,
    ) -> DocumentSymbol {
        DocumentSymbol {
            name: text.to_string(),
            detail: None,
            kind,
            tags: None,
            deprecated: None,
            range: self.lines.range(whole.start, whole.end),
            selection_range: self.lines.range(name.start, name.end),
            children: (!children.is_empty()).then_some(children),
        }
    }

    fn function(&self, function: &Function, kind: SymbolKind) -> DocumentSymbol {
        self.symbol(function.name, function.span, kind, Vec::new())
    }

    fn class(&self, class: &Class) -> DocumentSymbol {
        let children = class
            .members
            .iter()
            .map(|member| match member {
                Member::Method(method) => self.function(method, SymbolKind::METHOD),
                Member::Field(field) => {
                    self.symbol(field.name, field.span, SymbolKind::FIELD, vec![])
                }
                Member::Const(constant) => {
                    self.symbol(constant.name, constant.span, SymbolKind::CONSTANT, vec![])
                }
                Member::Property(property) => {
                    self.symbol(property.name, property.span, SymbolKind::PROPERTY, vec![])
                }
                Member::Indexer(indexer) => {
                    self.symbol(indexer.keyword, indexer.span, SymbolKind::PROPERTY, vec![])
                }
                Member::Constructor(constructor) => self.named(
                    "new",
                    Span::new(constructor.span.start, constructor.span.start),
                    constructor.span,
                    SymbolKind::CONSTRUCTOR,
                    vec![],
                ),
            })
            .collect();
        let kind = if class.is_struct {
            SymbolKind::STRUCT
        } else {
            SymbolKind::CLASS
        };
        self.symbol(class.name, class.span, kind, children)
    }

    fn interface(&self, interface: &Interface) -> DocumentSymbol {
        let mut children: Vec<DocumentSymbol> = interface
            .methods
            .iter()
            .map(|method| self.function(method, SymbolKind::METHOD))
            .collect();
        children.extend(interface.properties.iter().map(|property| {
            self.symbol(property.name, property.span, SymbolKind::PROPERTY, vec![])
        }));
        self.symbol(
            interface.name,
            interface.span,
            SymbolKind::INTERFACE,
            children,
        )
    }

    fn enumeration(&self, declaration: &Enum) -> DocumentSymbol {
        let mut children: Vec<DocumentSymbol> = declaration
            .values
            .iter()
            .map(|value| self.symbol(value.name, value.span, SymbolKind::ENUM_MEMBER, vec![]))
            .collect();
        children.extend(
            declaration
                .methods
                .iter()
                .map(|method| self.function(method, SymbolKind::METHOD)),
        );
        self.symbol(
            declaration.name,
            declaration.span,
            SymbolKind::ENUM,
            children,
        )
    }
}

/// The symbols of a file, nested: a class holds its members.
pub fn outline(file: &File, source: &str, lines: LineIndex) -> Vec<DocumentSymbol> {
    let builder = Builder { source, lines };
    let mut symbols = Vec::new();
    for item in &file.items {
        match item {
            Item::Function(function) => {
                symbols.push(builder.function(function, SymbolKind::FUNCTION))
            }
            Item::Class(class) => symbols.push(builder.class(class)),
            Item::Interface(interface) => symbols.push(builder.interface(interface)),
            Item::Enum(declaration) => symbols.push(builder.enumeration(declaration)),
            Item::Statement(statement) => match &statement.kind {
                StatementKind::Var { names, .. } => symbols.extend(names.iter().map(|&name| {
                    builder.symbol(name, statement.span, SymbolKind::VARIABLE, vec![])
                })),
                StatementKind::Const(constant) => symbols.push(builder.symbol(
                    constant.name,
                    constant.span,
                    SymbolKind::CONSTANT,
                    vec![],
                )),
                _ => {}
            },
        }
    }
    symbols
}

/// The same symbols as one flat list, for a client that cannot show a
/// tree (`hierarchicalDocumentSymbolSupport` unset): each member names its
/// container.
#[allow(deprecated)] // `deprecated` is a required field of the LSP type
pub fn flatten(symbols: Vec<DocumentSymbol>, uri: &Url) -> Vec<SymbolInformation> {
    fn walk(
        symbols: Vec<DocumentSymbol>,
        container: Option<&str>,
        uri: &Url,
        out: &mut Vec<SymbolInformation>,
    ) {
        for symbol in symbols {
            out.push(SymbolInformation {
                name: symbol.name.clone(),
                kind: symbol.kind,
                tags: None,
                deprecated: None,
                location: lsp_types::Location::new(uri.clone(), symbol.range),
                container_name: container.map(str::to_string),
            });
            walk(
                symbol.children.unwrap_or_default(),
                Some(&symbol.name),
                uri,
                out,
            );
        }
    }
    let mut out = Vec::new();
    walk(symbols, None, uri, &mut out);
    out
}
