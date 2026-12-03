//! Phase B, resolve names: walk every function, class and statement and
//! give each name its symbol, keeping track of which names are in scope.
//!
//! Entry points: `resolve_bodies`, called by `check` after the headers
//! (`hierarchy.rs`) are done; `Walker`, the state of the walk, which
//! `imports.rs`, `hierarchy.rs` and `lookup.rs` extend. Expressions are in
//! `resolve/expressions.rs`. docs/04-checker.md, "Symbols and scopes",
//! explains the scope chain this file builds.
//!
//! # Where the answers go
//!
//! The walker does not change the syntax tree. It writes each answer into
//! `Program::resolutions`, a table from the site of a name (its file and
//! span) to its symbol. A later stage that meets a name in the tree asks
//! the table with the name's span.
//!
//! Why a side table keyed by span, and not an id on every node, or a field
//! in the tree? The tree is plain data from bazz-syntax, and it has no ids;
//! adding them would mean numbering every node in the parser for the sake
//! of one later stage. A field filled in later would make every node carry
//! an "unknown yet" state. A span is already on every name, and two names
//! never share one in the same file, so (file, span) is a ready-made,
//! unique key, and the tree stays exactly what the parser built.

mod expressions;

use std::collections::HashMap;

use bazz_syntax::ast::{self, Item, StatementKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::imports::ImportId;
use crate::symbols::{FileId, NamespaceId, Symbol, SymbolId, SymbolKind, Visibility};
use crate::{duplicate, naming, Context, ParsedFile, MAIN};

pub(crate) fn resolve_bodies(files: &[ParsedFile], context: &mut Context) {
    for file in 0..files.len() {
        let mut walker = Walker::new(context, files, file);
        walker.scopes.push(Scope::default());
        for item in &files[file].ast.items {
            walker.item(item);
        }
    }
}

/// One level of the scope chain: a block, a function's parameters, a
/// class's type parameters. Lookup searches them innermost first.
#[derive(Default)]
pub(crate) struct Scope {
    pub(crate) names: HashMap<String, SymbolId>,
    /// Imports written inside this block, visible from their line on.
    pub(crate) imports: Vec<ImportId>,
}

/// The walk through one file.
pub(crate) struct Walker<'a> {
    pub(crate) context: &'a mut Context,
    pub(crate) files: &'a [ParsedFile],
    pub(crate) file: FileId,
    pub(crate) namespace: NamespaceId,
    /// The scope chain, outermost first.
    pub(crate) scopes: Vec<Scope>,
    /// The class or interface whose body is being walked.
    pub(crate) class: Option<SymbolId>,
    /// True inside a function or class of `main.bazz`, which sees every
    /// top-level variable of the script (lookup step 3).
    pub(crate) sees_script_variables: bool,
}

impl<'a> Walker<'a> {
    pub(crate) fn new(context: &'a mut Context, files: &'a [ParsedFile], file: FileId) -> Self {
        let namespace = context.file_namespaces[file];
        Walker {
            context,
            files,
            file,
            namespace,
            scopes: Vec::new(),
            class: None,
            sees_script_variables: false,
        }
    }

    pub(crate) fn text(&self, span: Span) -> &'a str {
        span.text(&self.files[self.file].source)
    }

    pub(crate) fn report(&mut self, diagnostic: Diagnostic) {
        self.context.report(self.file, diagnostic);
    }

    /// Writes down that the name at `span` is `symbol`.
    pub(crate) fn record(&mut self, span: Span, symbol: SymbolId) {
        self.context
            .program
            .resolutions
            .insert((self.file, span), symbol);
    }

    /// The symbol already recorded for the name at `span`: for a
    /// declaration, the one phase A made.
    pub(crate) fn symbol_at(&self, span: Span) -> Option<SymbolId> {
        self.context
            .program
            .resolutions
            .get(&(self.file, span))
            .copied()
    }

    /// Runs `walk` for a top-level function or class, with a fresh scope
    /// chain: a declaration does not see the statements of the script
    /// around it in order, it sees all of its variables (lookup step 3).
    fn in_declaration(&mut self, class: Option<SymbolId>, walk: impl FnOnce(&mut Self)) {
        let outer = std::mem::take(&mut self.scopes);
        self.class = class;
        self.sees_script_variables = self.files[self.file].path == MAIN;
        walk(self);
        self.scopes = outer;
        self.class = None;
        self.sees_script_variables = false;
    }

    fn item(&mut self, item: &ast::Item) {
        match item {
            Item::Function(function) => {
                self.in_declaration(None, |walker| walker.function(function))
            }
            Item::Class(class) => {
                let symbol = self.symbol_at(class.name);
                self.in_declaration(symbol, |walker| walker.class(class, symbol));
            }
            Item::Interface(interface) => {
                let symbol = self.symbol_at(interface.name);
                self.in_declaration(symbol, |walker| {
                    walker.push_type_parameters(symbol);
                    for method in &interface.methods {
                        walker.function(method);
                    }
                    for property in &interface.properties {
                        walker.lower(&property.ty);
                    }
                });
            }
            Item::Enum(declaration) => {
                let symbol = self.symbol_at(declaration.name);
                self.in_declaration(symbol, |walker| {
                    walker.scopes.push(Scope::default());
                    for value in declaration
                        .values
                        .iter()
                        .filter_map(|value| value.value.as_ref())
                    {
                        walker.expression(value);
                    }
                    for method in &declaration.methods {
                        walker.function(method);
                    }
                });
            }
            // Top-level imports were resolved with the headers.
            Item::Statement(ast::Statement {
                kind: StatementKind::Import(_),
                ..
            }) => {}
            Item::Statement(statement) => self.statement(statement),
        }
    }

    /// Pushes a scope holding the type parameters of a class or interface.
    pub(crate) fn push_type_parameters(&mut self, owner: Option<SymbolId>) {
        let mut scope = Scope::default();
        let parameters = owner
            .and_then(|owner| self.context.program.class_info(owner))
            .map(|info| info.type_parameters.clone())
            .unwrap_or_default();
        for parameter in parameters {
            let name = self.context.program.symbol(parameter).name.clone();
            scope.names.entry(name).or_insert(parameter);
        }
        self.scopes.push(scope);
    }

    fn class(&mut self, class: &ast::Class, symbol: Option<SymbolId>) {
        self.push_type_parameters(symbol);
        for member in &class.members {
            match member {
                ast::Member::Field(field) => {
                    self.lower(&field.ty);
                    if let Some(value) = &field.value {
                        self.expression(value);
                    }
                }
                ast::Member::Method(method) => self.function(method),
                ast::Member::Const(constant) => {
                    if let Some(ty) = &constant.ty {
                        self.lower(ty);
                    }
                    self.expression(&constant.value);
                }
                ast::Member::Constructor(constructor) => {
                    self.scopes.push(Scope::default());
                    self.parameters(&constructor.parameters);
                    self.statements(&constructor.body);
                    self.scopes.pop();
                }
                ast::Member::Property(property) => {
                    self.lower(&property.ty);
                    self.property_body(&property.body);
                }
                ast::Member::Indexer(indexer) => {
                    self.scopes.push(Scope::default());
                    self.parameters(std::slice::from_ref(&indexer.parameter));
                    self.lower(&indexer.ty);
                    self.property_body(&indexer.body);
                    self.scopes.pop();
                }
            }
        }
        self.scopes.pop();
    }

    /// The accessors of a property or an indexer. Each body has a scope
    /// of its own; a `set` also holds `value`, the value being assigned
    /// (spec chapter 6, "Properties").
    ///
    /// `value` is not written anywhere as a declaration, so its symbol is
    /// recorded at the word `set`: phase C finds it there to give it the
    /// type of the property.
    fn property_body(&mut self, body: &ast::PropertyBody) {
        let (get, set) = match body {
            ast::PropertyBody::Expression(value) => return self.expression(value),
            ast::PropertyBody::Accessors { get, set } => (get, set),
        };
        if let Some(block) = get.as_ref().and_then(|get| get.body.as_ref()) {
            self.block(block);
        }
        let Some(set) = set else {
            return;
        };
        let mut scope = Scope::default();
        let value = self.context.program.add(Symbol {
            name: "value".to_string(),
            kind: SymbolKind::Parameter,
            visibility: Visibility::Public,
            site: Some((self.file, set.keyword)),
            parent: None,
        });
        self.record(set.keyword, value);
        scope.names.insert("value".to_string(), value);
        self.scopes.push(scope);
        if let Some(block) = &set.body {
            self.statements(block);
        }
        self.scopes.pop();
    }

    /// A function, a method or an interface method. Its type parameters,
    /// parameters and body share one scope, so `var x` in the body of a
    /// function with a parameter `x` is E0018, not a hidden name.
    fn function(&mut self, function: &ast::Function) {
        self.scopes.push(Scope::default());
        let owner = self.symbol_at(function.name);
        let mut type_parameters = Vec::new();
        for &name in &function.type_parameters {
            type_parameters.extend(self.declare(name, SymbolKind::TypeParameter, owner, None));
        }
        self.parameters(&function.parameters);
        if let Some(result) = &function.result {
            self.lower(result);
        }
        self.constraints(&function.constraints, &type_parameters);
        if let Some(body) = &function.body {
            self.statements(body);
        }
        self.scopes.pop();
    }

    pub(crate) fn parameters(&mut self, parameters: &[ast::Parameter]) {
        for parameter in parameters {
            if let Some(ty) = &parameter.ty {
                self.lower(ty);
            }
            self.declare(parameter.name, SymbolKind::Parameter, None, None);
        }
    }

    fn block(&mut self, block: &ast::Block) {
        self.scopes.push(Scope::default());
        self.statements(block);
        self.scopes.pop();
    }

    /// The statements of a block, in the current scope.
    pub(crate) fn statements(&mut self, block: &ast::Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    /// A statement. The variables its `is` tests bind live in a scope of
    /// the statement's own (spec chapter 5, "Type patterns"): an `if` and
    /// its blocks see them, the statements after it do not, so two `if`s
    /// in a row may both bind `c`. A `var` or `const` declares its own
    /// name after that scope ends, in the block.
    fn statement(&mut self, statement: &ast::Statement) {
        let declares = matches!(
            statement.kind,
            StatementKind::Var { .. } | StatementKind::Const(_) | StatementKind::Import(_)
        );
        if !declares {
            self.scopes.push(Scope::default());
        }
        self.statement_in_scope(statement);
        if !declares {
            self.scopes.pop();
        }
    }

    fn statement_in_scope(&mut self, statement: &ast::Statement) {
        match &statement.kind {
            StatementKind::Var { names, ty, value } => {
                if let Some(ty) = ty {
                    self.lower(ty);
                }
                if let Some(value) = value {
                    self.bindings_scope(value);
                }
                // The help of W0005 suggests assigning instead, with the
                // value as written; that only reads well for one name.
                let hint = value
                    .as_ref()
                    .filter(|_| names.len() == 1)
                    .map(|value| value.span);
                for &name in names {
                    self.declare(name, SymbolKind::Variable, None, hint);
                }
            }
            StatementKind::Const(constant) => {
                if let Some(ty) = &constant.ty {
                    self.lower(ty);
                }
                self.bindings_scope(&constant.value);
                self.declare(constant.name, SymbolKind::Const, None, None);
            }
            StatementKind::Assign { target, value, .. } => {
                // `_ = ...` throws the value away; `_` is not a name to look up.
                let is_discard = matches!(target.kind, ast::ExpressionKind::Name)
                    && self.text(target.span) == "_";
                if !is_discard {
                    self.expression(target);
                }
                self.expression(value);
            }
            StatementKind::Expression(expression) | StatementKind::Defer(expression) => {
                self.expression(expression)
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.expression(condition);
                self.block(then_block);
                if let Some(else_branch) = else_branch {
                    self.statement(else_branch);
                }
            }
            StatementKind::While { condition, body } => {
                self.expression(condition);
                self.block(body);
            }
            // The loop variables and the body share one scope, as the
            // parameters and the body of a function do.
            StatementKind::For {
                index,
                variable,
                iterable,
                body,
            } => {
                self.expression(iterable);
                self.scopes.push(Scope::default());
                for &name in index.iter().chain([variable]) {
                    self.declare(name, SymbolKind::Variable, None, None);
                }
                self.statements(body);
                self.scopes.pop();
            }
            StatementKind::Return(values) => {
                for value in values {
                    self.expression(value);
                }
            }
            StatementKind::Break | StatementKind::Continue | StatementKind::Throw(None) => {}
            StatementKind::Throw(Some(value)) => self.expression(value),
            StatementKind::Try {
                body,
                catches,
                finally,
            } => {
                self.block(body);
                // The name of a catch and its block share one scope, as
                // the variable of a `for` and its body do.
                for catch in catches {
                    self.lower(&catch.ty);
                    self.scopes.push(Scope::default());
                    self.declare(catch.name, SymbolKind::Variable, None, None);
                    self.statements(&catch.body);
                    self.scopes.pop();
                }
                if let Some(finally) = finally {
                    self.block(finally);
                }
            }
            StatementKind::Block(block) => self.block(block),
            StatementKind::Import(import) => {
                let ids = self.import(import, statement.span);
                self.scopes.last_mut().expect("a scope").imports.extend(ids);
            }
        }
    }

    /// The value of a `var` or a `const`, in a scope for the variables
    /// its `is` tests bind.
    fn bindings_scope(&mut self, value: &ast::Expression) {
        self.scopes.push(Scope::default());
        self.expression(value);
        self.scopes.pop();
    }

    /// Declares a local name in the innermost scope and returns its symbol,
    /// after checking its spelling (W0006),
    /// or `None` for `_`, which declares nothing (spec chapter 2).
    ///
    /// The same name twice in one scope is E0018. A name that hides a
    /// variable or parameter of an outer scope, or a script variable seen
    /// from a function, is W0005; `hint` is the value of a `var`, for the
    /// help line. A name phase A already declared (a top-level `var` of
    /// `main.bazz`) keeps its symbol: it only enters the scope here, so
    /// the script sees it from its line on.
    pub(crate) fn declare(
        &mut self,
        name: Span,
        kind: SymbolKind,
        parent: Option<SymbolId>,
        hint: Option<Span>,
    ) -> Option<SymbolId> {
        let text = self.text(name);
        if text == "_" {
            return None;
        }
        if let Some(id) = self.symbol_at(name) {
            self.scopes
                .last_mut()
                .expect("a scope")
                .names
                .insert(text.to_string(), id);
            return Some(id);
        }
        let rule = match kind {
            SymbolKind::Parameter => &naming::PARAMETER,
            SymbolKind::Const => &naming::CONSTANT,
            SymbolKind::TypeParameter => &naming::TYPE_PARAMETER,
            _ => &naming::VARIABLE,
        };
        if let Some(diagnostic) = naming::check(text, name, rule) {
            self.report(diagnostic);
        }
        let site = (self.file, name);
        let id = self.context.program.add(Symbol {
            name: text.to_string(),
            kind,
            visibility: Visibility::Public,
            site: Some(site),
            parent,
        });
        self.record(name, id);
        let first = self
            .scopes
            .last()
            .expect("a scope")
            .names
            .get(text)
            .copied();
        if let Some(first) = first {
            let first = self
                .context
                .program
                .symbol(first)
                .site
                .expect("a local has a site");
            let diagnostic = duplicate(self.files, site, text, first);
            self.report(diagnostic);
            return Some(id);
        }
        if let Some(outer) = self.outer_variable(text) {
            self.hides(name, outer, hint);
        }
        let scope = self.scopes.last_mut().expect("a scope");
        scope.names.insert(text.to_string(), id);
        Some(id)
    }

    /// The variable or parameter called `name` that a new declaration in
    /// the innermost scope would hide.
    fn outer_variable(&self, name: &str) -> Option<SymbolId> {
        let (_, outer) = self.scopes.split_last()?;
        let in_scopes = outer.iter().rev().find_map(|scope| scope.names.get(name));
        let script = self
            .sees_script_variables
            .then(|| self.context.script_variables.get(name))
            .flatten();
        in_scopes.or(script).copied().filter(|&id| {
            matches!(
                self.context.program.symbol(id).kind,
                SymbolKind::Variable | SymbolKind::Parameter | SymbolKind::Const
            )
        })
    }

    /// W0005: the name at `name` hides `outer`.
    fn hides(&mut self, name: Span, outer: SymbolId, hint: Option<Span>) {
        let text = self.text(name);
        let site = self
            .context
            .program
            .symbol(outer)
            .site
            .expect("a variable has a site");
        let line = site.1.start_position(&self.files[site.0].source).line;
        let mut letters = text.chars();
        let capitalized: String = letters
            .next()
            .map(|first| first.to_ascii_uppercase())
            .into_iter()
            .chain(letters)
            .collect();
        let mut help = format!("give it its own name, such as `inner{capitalized}`");
        if let Some(value) = hint {
            help.push_str(&format!(
                ", or assign the outer one: `{text} = {}`",
                self.text(value)
            ));
        }
        self.report(
            Diagnostic::warning(
                "W0005",
                format!("`{text}` hides the variable declared on line {line}"),
                name,
                format!("this is a new `{text}`"),
            )
            .with_help(help),
        );
    }
}

#[cfg(test)]
mod tests;
