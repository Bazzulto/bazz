//! A walk through one file's syntax tree that collects what an editor asks
//! about: the declarations with their docs and headers, every member
//! access and call, and the spans that scope a local name.
//!
//! Entry point: `FileIndex::build`.
//!
//! The checker already knows what each name means (`Program::resolutions`)
//! and the type of each expression (`Program::expression_types`), keyed by
//! span. What it does not keep is the tree's shape around them: which doc
//! comment belongs to a name, which `.` has which receiver, where a block
//! ends. This walk gathers just that, once per file.

use std::collections::HashMap;
use std::sync::OnceLock;

use bazz_check::library::{self, LibraryFile};

use bazz_syntax::ast::{
    Block, Class, Doc, Enum, Expression, ExpressionKind, File, Function, Interface, Item,
    LambdaBody, Member, Pattern, PropertyBody, Statement, StatementKind, StringPart,
};
use bazz_syntax::span::Span;

/// One declaration, as an editor shows it.
pub struct Decl<'a> {
    pub doc: Option<&'a Doc>,
    /// The declaration up to its body, on one line: `public function
    /// Area() Float`.
    pub header: String,
    pub is_static: bool,
    /// The text of each parameter, `radius: Float`, for signature help.
    pub parameters: Vec<String>,
}

pub struct FileIndex<'a> {
    pub source: &'a str,
    /// Declarations by the span of their name.
    pub decls: HashMap<Span, Decl<'a>>,
    /// The constructors of each class, by the span of the class's name.
    pub constructors: HashMap<Span, Vec<Decl<'a>>>,
    /// Every `object.name` expression.
    pub members: Vec<&'a Expression>,
    /// Every call and every `new`.
    pub calls: Vec<&'a Expression>,
    /// Spans that end the life of the names declared inside them.
    pub scopes: Vec<Span>,
    /// Classes, structs and interfaces: their span and their name.
    pub classes: Vec<(Span, Span)>,
    /// Functions, methods, constructors and lambdas.
    pub functions: Vec<Span>,
}

impl<'a> FileIndex<'a> {
    pub fn build(file: &'a File, source: &'a str) -> FileIndex<'a> {
        let mut index = FileIndex {
            source,
            decls: HashMap::new(),
            constructors: HashMap::new(),
            members: Vec::new(),
            calls: Vec::new(),
            scopes: vec![file.span],
            classes: Vec::new(),
            functions: Vec::new(),
        };
        for item in &file.items {
            match item {
                Item::Function(function) => index.function(function),
                Item::Class(class) => index.class(class),
                Item::Interface(interface) => index.interface(interface),
                Item::Enum(declaration) => index.enumeration(declaration),
                Item::Statement(statement) => index.statement(statement),
            }
        }
        index
    }

    /// The text of `start..end` with runs of whitespace as one space.
    fn header(&self, start: usize, end: usize) -> String {
        let text = &self.source[start..end.max(start)];
        let words: Vec<&str> = text.split_whitespace().collect();
        words.join(" ").trim_end_matches('{').trim_end().to_string()
    }

    fn parameters(&self, parameters: &[bazz_syntax::ast::Parameter]) -> Vec<String> {
        parameters
            .iter()
            .map(|parameter| self.header(parameter.span.start, parameter.span.end))
            .collect()
    }

    fn function(&mut self, function: &'a Function) {
        let end = function
            .body
            .as_ref()
            .map_or(function.span.end, |body| body.span.start);
        self.decls.insert(
            function.name,
            Decl {
                doc: function.doc.as_ref(),
                header: self.header(function.span.start, end),
                is_static: function.is_static,
                parameters: self.parameters(&function.parameters),
            },
        );
        self.functions.push(function.span);
        self.scopes.push(function.span);
        if let Some(body) = &function.body {
            self.block(body);
        }
    }

    fn class(&mut self, class: &'a Class) {
        let header_end = self.source[class.name.end..]
            .find('{')
            .map_or(class.span.end, |at| class.name.end + at);
        self.decls.insert(
            class.name,
            Decl {
                doc: class.doc.as_ref(),
                header: self.header(class.span.start, header_end),
                is_static: false,
                parameters: Vec::new(),
            },
        );
        self.classes.push((class.span, class.name));
        for member in &class.members {
            self.member(class, member);
        }
    }

    fn member(&mut self, class: &'a Class, member: &'a Member) {
        match member {
            Member::Method(method) => self.function(method),
            Member::Field(field) => {
                self.decls.insert(
                    field.name,
                    Decl {
                        doc: field.doc.as_ref(),
                        header: self.header(field.span.start, field.ty.span.end),
                        is_static: field.is_static,
                        parameters: Vec::new(),
                    },
                );
                if let Some(value) = &field.value {
                    self.expression(value);
                }
            }
            Member::Const(constant) => {
                let end = constant
                    .ty
                    .as_ref()
                    .map_or(constant.name.end, |ty| ty.span.end);
                self.decls.insert(
                    constant.name,
                    Decl {
                        doc: constant.doc.as_ref(),
                        header: self.header(constant.span.start, end),
                        is_static: true,
                        parameters: Vec::new(),
                    },
                );
                self.expression(&constant.value);
            }
            Member::Property(property) => {
                self.decls.insert(
                    property.name,
                    Decl {
                        doc: property.doc.as_ref(),
                        header: self.header(property.span.start, property.ty.span.end),
                        is_static: property.is_static,
                        parameters: Vec::new(),
                    },
                );
                self.property_body(&property.body);
            }
            Member::Indexer(indexer) => {
                self.decls.insert(
                    indexer.keyword,
                    Decl {
                        doc: indexer.doc.as_ref(),
                        header: self.header(indexer.span.start, indexer.ty.span.end),
                        is_static: false,
                        parameters: self.parameters(std::slice::from_ref(&indexer.parameter)),
                    },
                );
                self.property_body(&indexer.body);
            }
            Member::Constructor(constructor) => {
                let declaration = Decl {
                    doc: constructor.doc.as_ref(),
                    header: self.header(constructor.span.start, constructor.body.span.start),
                    is_static: false,
                    parameters: self.parameters(&constructor.parameters),
                };
                self.constructors
                    .entry(class.name)
                    .or_default()
                    .push(declaration);
                self.functions.push(constructor.span);
                self.scopes.push(constructor.span);
                self.block(&constructor.body);
            }
        }
    }

    fn property_body(&mut self, body: &'a PropertyBody) {
        match body {
            PropertyBody::Expression(value) => self.expression(value),
            PropertyBody::Accessors { get, set } => {
                for accessor in [get, set].into_iter().flatten() {
                    if let Some(block) = &accessor.body {
                        self.block(block);
                    }
                }
            }
        }
    }

    fn interface(&mut self, interface: &'a Interface) {
        let header_end = self.source[interface.name.end..]
            .find('{')
            .map_or(interface.span.end, |at| interface.name.end + at);
        self.decls.insert(
            interface.name,
            Decl {
                doc: interface.doc.as_ref(),
                header: self.header(interface.span.start, header_end),
                is_static: false,
                parameters: Vec::new(),
            },
        );
        self.classes.push((interface.span, interface.name));
        for method in &interface.methods {
            self.function(method);
        }
        for property in &interface.properties {
            self.decls.insert(
                property.name,
                Decl {
                    doc: property.doc.as_ref(),
                    header: self.header(property.span.start, property.ty.span.end),
                    is_static: property.is_static,
                    parameters: Vec::new(),
                },
            );
        }
    }

    fn enumeration(&mut self, declaration: &'a Enum) {
        let header_end = self.source[declaration.name.end..]
            .find('{')
            .map_or(declaration.span.end, |at| declaration.name.end + at);
        self.decls.insert(
            declaration.name,
            Decl {
                doc: declaration.doc.as_ref(),
                header: self.header(declaration.span.start, header_end),
                is_static: false,
                parameters: Vec::new(),
            },
        );
        self.classes.push((declaration.span, declaration.name));
        for value in &declaration.values {
            self.decls.insert(
                value.name,
                Decl {
                    doc: value.doc.as_ref(),
                    header: self.header(value.name.start, value.name.end),
                    is_static: true,
                    parameters: Vec::new(),
                },
            );
            if let Some(expression) = &value.value {
                self.expression(expression);
            }
        }
        for method in &declaration.methods {
            self.function(method);
        }
    }

    fn block(&mut self, block: &'a Block) {
        self.scopes.push(block.span);
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &'a Statement) {
        match &statement.kind {
            StatementKind::Var { value, .. } => {
                if let Some(value) = value {
                    self.expression(value);
                }
            }
            StatementKind::Const(constant) => self.expression(&constant.value),
            StatementKind::Assign { target, value, .. } => {
                self.expression(target);
                self.expression(value);
            }
            StatementKind::Expression(value) | StatementKind::Defer(value) => {
                self.expression(value)
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => {
                self.expression(condition);
                self.block(then_block);
                if let Some(branch) = else_branch {
                    self.statement(branch);
                }
            }
            StatementKind::While { condition, body } => {
                self.expression(condition);
                self.block(body);
            }
            StatementKind::For { iterable, body, .. } => {
                self.scopes.push(statement.span);
                self.expression(iterable);
                self.block(body);
            }
            StatementKind::Return(values) => values.iter().for_each(|value| self.expression(value)),
            StatementKind::Throw(value) => {
                if let Some(value) = value {
                    self.expression(value);
                }
            }
            StatementKind::Try {
                body,
                catches,
                finally,
            } => {
                self.block(body);
                for catch in catches {
                    self.scopes.push(catch.span);
                    self.block(&catch.body);
                }
                if let Some(finally) = finally {
                    self.block(finally);
                }
            }
            StatementKind::Block(block) => self.block(block),
            StatementKind::Break | StatementKind::Continue | StatementKind::Import(_) => {}
        }
    }

    fn expression(&mut self, expression: &'a Expression) {
        match &expression.kind {
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Call {
                callee, arguments, ..
            } => {
                self.calls.push(expression);
                self.expression(callee);
                arguments
                    .iter()
                    .for_each(|argument| self.expression(argument));
            }
            ExpressionKind::Member { object, .. } => {
                self.members.push(expression);
                self.expression(object);
            }
            ExpressionKind::Index { object, index } => {
                self.expression(object);
                self.expression(index);
            }
            ExpressionKind::Lambda { body, .. } => {
                self.functions.push(expression.span);
                self.scopes.push(expression.span);
                match body {
                    LambdaBody::Expression(value) => self.expression(value),
                    LambdaBody::Block(block) => self.block(block),
                }
            }
            ExpressionKind::List(items) | ExpressionKind::Tuple(items) => {
                items.iter().for_each(|item| self.expression(item))
            }
            ExpressionKind::New { arguments, .. } => {
                self.calls.push(expression);
                arguments
                    .iter()
                    .for_each(|argument| self.expression(argument));
            }
            ExpressionKind::Initializer { fields, .. }
            | ExpressionKind::AnonymousObject(fields)
            | ExpressionKind::DynamicObject(fields) => fields
                .iter()
                .for_each(|field| self.expression(&field.value)),
            ExpressionKind::Parenthesized(inner) | ExpressionKind::Try(inner) => {
                self.expression(inner)
            }
            ExpressionKind::Is { value, pattern } => {
                self.expression(value);
                self.pattern(pattern);
            }
            ExpressionKind::Switch { subject, arms } => {
                self.expression(subject);
                for arm in arms {
                    self.scopes.push(arm.span);
                    self.pattern(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.expression(guard);
                    }
                    self.expression(&arm.value);
                }
            }
            ExpressionKind::String(parts) => {
                for part in parts {
                    if let StringPart::Interpolation(inner) = part {
                        self.expression(inner);
                    }
                }
            }
            _ => {}
        }
    }

    fn pattern(&mut self, pattern: &'a Pattern) {
        if let Pattern::Value(value) = pattern {
            self.expression(value);
        }
    }

    /// The smallest scope that holds `span`: where a name declared at
    /// `span` can be used.
    pub fn scope_of(&self, span: Span) -> Span {
        self.scopes
            .iter()
            .copied()
            .filter(|scope| scope.start <= span.start && span.end <= scope.end)
            .min_by_key(Span::len)
            .expect("the file's own span holds every span")
    }

    pub fn inside_function(&self, offset: usize) -> bool {
        self.functions
            .iter()
            .any(|function| function.start <= offset && offset <= function.end)
    }

    /// The class, struct or interface whose braces hold `offset`.
    pub fn class_at(&self, offset: usize) -> Option<Span> {
        self.classes
            .iter()
            .filter(|(span, _)| span.start <= offset && offset <= span.end)
            .min_by_key(|(span, _)| span.len())
            .map(|&(_, name)| name)
    }
}

/// The indexes of the library's declaration files, built once: they never
/// change while `bazz` runs.
pub fn library_index(file: &'static LibraryFile) -> &'static FileIndex<'static> {
    static INDEXES: OnceLock<Vec<(&'static str, FileIndex<'static>)>> = OnceLock::new();
    let indexes = INDEXES.get_or_init(|| {
        library::all_files()
            .map(|file| (file.path, FileIndex::build(&file.file, file.source)))
            .collect()
    });
    &indexes
        .iter()
        .find(|(path, _)| *path == file.path)
        .expect("every library file is indexed")
        .1
}

/// The indexes of the files of one analysis, each built the first time it
/// is asked for.
pub struct Indexes<'a> {
    files: &'a [bazz_check::ParsedFile],
    built: HashMap<usize, FileIndex<'a>>,
}

impl<'a> Indexes<'a> {
    pub fn new(files: &'a [bazz_check::ParsedFile]) -> Indexes<'a> {
        Indexes {
            files,
            built: HashMap::new(),
        }
    }

    pub fn get(&mut self, file: usize) -> &FileIndex<'a> {
        let files = self.files;
        self.built
            .entry(file)
            .or_insert_with(|| FileIndex::build(&files[file].ast, &files[file].source))
    }
}
