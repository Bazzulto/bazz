//! The compiler: turns the checked syntax tree into the instructions of
//! `bytecode.rs`.
//!
//! Entry point: `compile`, which compiles every function, method,
//! constructor, accessor and initial value of the program, and the script.
//! docs/06-vm.md, "The compiler", explains it with examples.
//!
//! The work is split in three:
//!
//! - this file: the units, their slots, how a name becomes a slot, a cell,
//!   a capture or a global, and the places a jump must clean up;
//! - `statements`: blocks, loops, `return`, `try`, assignment;
//! - `expressions`: everything that computes a value, calls included;
//! - `captures`: which variables a lambda captures, found before anything
//!   is compiled.
//!
//! # One pass, the checker's answers as operands
//!
//! The compiler walks each body once, in the order the tree-walking
//! interpreter of step 1 evaluated it, and writes one instruction for each
//! thing that interpreter did. It never decides a type or an overload: it
//! copies the checker's answer into the instruction. What only the running
//! program knows (the class of an object, the type `T` stands for) stays a
//! question the instruction asks when it runs.
//!
//! # Where each instruction points
//!
//! Every instruction has a span (`Unit::spans`): the expression being
//! evaluated when it runs. The compiler keeps it in `Builder::at`, which it
//! sets when it starts an expression and when a call or a member read
//! moves it, where the interpreter of step 1 did. A stack trace, a field
//! read before it is set, and the trace of a fatal error read it. One
//! place differs: after `&&`, `||`, a `try` expression or a `switch`, the
//! interpreter's `at` was wherever the branch that ran left it, which only
//! the running program knows; the compiler points what follows at the
//! whole expression instead (`join`).

mod captures;
mod expressions;
mod statements;

use std::collections::{HashMap, HashSet};

use bazz_check::symbols::{FileId, Program, SymbolId, SymbolKind};
use bazz_check::types::{Type, TypeId};
use bazz_check::ParsedFile;
use bazz_syntax::ast::{self, Block, Expression, Item, Member, PropertyBody, StatementKind};
use bazz_syntax::span::Span;

use super::bytecode::{
    Capture, Compiled, DebugInfo, LocalVariable, Op, Parameter, StatementStart, Unit,
};
use super::{Code, Common, Index, Options};
use crate::value::Value;

/// Compiles a checked program.
pub(crate) fn compile(
    program: &Program,
    files: &[ParsedFile],
    index: &Index,
    common: &Common,
    options: Options,
) -> Compiled {
    let mut compiler = Compiler {
        program,
        files,
        index,
        object: common.object,
        release: options.release,
        captured: captures::captured(program, files),
        globals: HashMap::new(),
        compiled: Compiled::default(),
        open: Vec::new(),
    };
    compiler.find_globals();
    compiler.declarations();
    compiler.compiled.globals = compiler.globals.len();
    let mut globals: Vec<(usize, SymbolId)> = compiler
        .globals
        .iter()
        .map(|(&symbol, &number)| (number, symbol))
        .collect();
    globals.sort();
    compiler.compiled.global_symbols = globals.into_iter().map(|(_, symbol)| symbol).collect();
    compiler.compiled
}

struct Compiler<'a, 'i> {
    program: &'a Program,
    files: &'a [ParsedFile],
    index: &'i Index,
    /// The type of an expression the checker wrote no type for.
    object: TypeId,
    release: bool,
    /// The variables some lambda captures: they live in cells.
    captured: HashSet<SymbolId>,
    /// The variables the script declares at its top level, by number.
    globals: HashMap<SymbolId, usize>,
    compiled: Compiled,
    /// The units being compiled, the innermost last: a lambda is compiled
    /// while the unit that makes it is open, so it can find the variables
    /// it captures there.
    open: Vec<Builder<'a>>,
}

/// The code of a unit: statements that end with `return`, or one
/// expression whose value is the result.
#[derive(Clone, Copy)]
enum Body<'a> {
    Block(&'a Block),
    Expression(&'a Expression),
}

/// A unit being compiled.
struct Builder<'a> {
    code: Code,
    file: FileId,
    class: Option<SymbolId>,
    result: Option<TypeId>,
    parameters: Vec<Parameter>,
    ops: Vec<Op>,
    spans: Vec<Span>,
    /// The span the next instruction gets (see the top of this file).
    at: Span,
    /// Each variable's slot, and whether it lives in a cell.
    locals: HashMap<SymbolId, (usize, bool)>,
    slots: usize,
    captures: Vec<(SymbolId, Capture)>,
    /// Where each statement starts, and the variables with their scopes,
    /// for a debugger (`DebugInfo`).
    statements: Vec<StatementStart>,
    variables: Vec<LocalVariable>,
    /// What a `break`, `continue` or `return` leaves on its way out.
    scopes: Vec<Scope<'a>>,
    /// How many blocks deep the code being compiled is.
    depth: usize,
    /// The script, whose top-level variables are globals.
    script: bool,
}

/// Something a jump out of it must undo.
enum Scope<'a> {
    /// A loop: where `continue` goes, and the `break`s to patch.
    Loop { top: usize, breaks: Vec<usize> },
    /// The body of a `try`, or a `catch` of a `try` with `finally`: its
    /// handler is popped.
    Handler,
    /// A `catch` block: its exception stops being the one caught.
    Caught,
    /// A `try` with `finally`: the `finally` runs.
    Finally(&'a Block),
}

/// Where a variable lives.
#[derive(Clone, Copy)]
enum Access {
    Local(usize),
    Cell(usize),
    Capture(usize),
    Global(usize),
}

impl<'a, 'i> Compiler<'a, 'i> {
    // ----- What to compile -----

    /// The variables of the script's top level: the functions see them.
    fn find_globals(&mut self) {
        let Some(main) = self.files.iter().position(|f| f.path == bazz_check::MAIN) else {
            return;
        };
        for item in &self.files[main].ast.items {
            if let Item::Statement(statement) = item {
                if let StatementKind::Var { names, .. } = &statement.kind {
                    for &name in names {
                        if let Some(&symbol) = self.program.resolutions.get(&(main, name)) {
                            let next = self.globals.len();
                            self.globals.entry(symbol).or_insert(next);
                        }
                    }
                }
            }
        }
    }

    /// Compiles every declaration with code, file by file, in source order
    /// (so the listing of `--dump-bytecode` is always the same), then the
    /// script.
    fn declarations(&mut self) {
        // The program's files, then the script, then the library's files:
        // the listing of `--dump-bytecode` leaves the library out, and keeps
        // the script last of what it shows.
        for library in [false, true] {
            if library {
                if let Some(main) = self.files.iter().position(|f| f.path == bazz_check::MAIN) {
                    self.compiled.script = Some(self.script(main));
                }
            }
            self.declare_files(library);
        }
    }

    fn declare_files(&mut self, library: bool) {
        for (file, parsed) in self.files.iter().enumerate() {
            if parsed.library != library {
                continue;
            }
            let symbol = |span: Span| self.program.resolutions.get(&(file, span)).copied();
            for item in &parsed.ast.items {
                match item {
                    Item::Function(function) => self.function(file, function),
                    Item::Class(class) => self.class(file, class),
                    Item::Interface(interface) => {
                        for property in &interface.properties {
                            self.property(file, property);
                        }
                    }
                    Item::Enum(declaration) => {
                        for value in &declaration.values {
                            if let (Some(id), Some(written)) = (symbol(value.name), &value.value) {
                                let unit = self.unit(
                                    file,
                                    Code::Value(id),
                                    None,
                                    None,
                                    &[],
                                    Body::Expression(written),
                                );
                                self.compiled.values.insert(id, unit);
                            }
                        }
                        for method in &declaration.methods {
                            self.function(file, method);
                        }
                    }
                    Item::Statement(statement) => {
                        if let StatementKind::Const(constant) = &statement.kind {
                            self.constant(file, constant);
                        }
                    }
                }
            }
        }
    }

    fn function(&mut self, file: FileId, function: &'a ast::Function) {
        let (Some(id), Some(body)) = (self.resolution(file, function.name), &function.body) else {
            return;
        };
        let parameters = self.parameter_symbols(file, &function.parameters);
        let result = self.program.signatures.get(&id).map(|s| s.result);
        let class = self.program.symbol(id).parent;
        let code = Code::Function(id);
        let unit = self.unit(file, code, class, result, &parameters, Body::Block(body));
        self.compiled.functions.insert(id, unit);
    }

    fn class(&mut self, file: FileId, class: &'a ast::Class) {
        let Some(class_id) = self.resolution(file, class.name) else {
            return;
        };
        let mut constructors = 0;
        for member in &class.members {
            match member {
                Member::Method(method) => self.function(file, method),
                // Rust builds the objects of the library's classes.
                Member::Constructor(_) if self.files[file].library => {}
                Member::Constructor(constructor) => {
                    let parameters = self.parameter_symbols(file, &constructor.parameters);
                    let unit = self.unit(
                        file,
                        Code::Constructor(class_id),
                        Some(class_id),
                        None,
                        &parameters,
                        Body::Block(&constructor.body),
                    );
                    self.compiled
                        .constructors
                        .insert((class_id, constructors), unit);
                    constructors += 1;
                }
                Member::Field(field) => {
                    let (Some(id), Some(value)) = (self.resolution(file, field.name), &field.value)
                    else {
                        continue;
                    };
                    let class = self.program.symbol(id).parent;
                    let ty = self.program.symbol_types.get(&id).copied();
                    let body = Body::Expression(value);
                    let unit = self.unit(file, Code::Value(id), class, ty, &[], body);
                    self.compiled.values.insert(id, unit);
                }
                Member::Property(property) => self.property(file, property),
                Member::Indexer(indexer) => self.indexer(file, indexer),
                Member::Const(constant) => self.constant(file, constant),
            }
        }
    }

    /// A constant of a class or of the top level: its value, computed the
    /// first time it is read.
    fn constant(&mut self, file: FileId, constant: &'a ast::Const) {
        let Some(id) = self.resolution(file, constant.name) else {
            return;
        };
        let class = self.program.symbol(id).parent;
        let class = class.filter(|class| self.index.classes.contains_key(class));
        let ty = self.program.symbol_types.get(&id).copied();
        let body = Body::Expression(&constant.value);
        let unit = self.unit(file, Code::Value(id), class, ty, &[], body);
        self.compiled.values.insert(id, unit);
    }

    fn property(&mut self, file: FileId, property: &'a ast::Property) {
        let Some(id) = self.resolution(file, property.name) else {
            return;
        };
        self.accessors(file, id, &property.body, &[]);
    }

    fn indexer(&mut self, file: FileId, indexer: &'a ast::Indexer) {
        let Some(id) = self.resolution(file, indexer.keyword) else {
            return;
        };
        let index = self.program.resolutions[&(file, indexer.parameter.name)];
        self.accessors(file, id, &indexer.body, &[index]);
    }

    /// The `get` and `set` with code of a property or an indexer (an auto
    /// property has none: its value is in a slot of the object).
    /// `parameters` are the indexer's; a `set` adds its `value`.
    fn accessors(
        &mut self,
        file: FileId,
        id: SymbolId,
        body: &'a PropertyBody,
        parameters: &[SymbolId],
    ) {
        let class = self.program.symbol(id).parent;
        let ty = self.program.symbol_types.get(&id).copied();
        let (get, set) = match body {
            PropertyBody::Expression(value) => (Some(Body::Expression(value)), None),
            PropertyBody::Accessors { get, set } => (
                get.as_ref()
                    .and_then(|get| get.body.as_ref())
                    .map(Body::Block),
                set.as_ref()
                    .and_then(|set| Some((set.keyword, set.body.as_ref()?))),
            ),
        };
        if let Some(get) = get {
            let unit = self.unit(file, Code::Getter(id), class, ty, parameters, get);
            self.compiled.getters.insert(id, unit);
        }
        if let Some((keyword, block)) = set {
            let mut parameters = parameters.to_vec();
            parameters.push(self.program.resolutions[&(file, keyword)]);
            let body = Body::Block(block);
            let unit = self.unit(file, Code::Setter(id), class, None, &parameters, body);
            self.compiled.setters.insert(id, unit);
        }
    }

    /// The statements of `main.bazz`, top to bottom.
    fn script(&mut self, file: FileId) -> usize {
        self.open.push(Builder::new(
            Code::Script,
            file,
            None,
            None,
            Span::new(0, 0),
        ));
        self.builder().script = true;
        for item in &self.files[file].ast.items {
            if let Item::Statement(statement) = item {
                self.statement(statement);
            }
        }
        self.emit(Op::Push(Value::Null));
        self.emit(Op::Return);
        self.close()
    }

    /// Compiles one unit and gives its number.
    fn unit(
        &mut self,
        file: FileId,
        code: Code,
        class: Option<SymbolId>,
        result: Option<TypeId>,
        parameters: &[SymbolId],
        body: Body<'a>,
    ) -> usize {
        let span = match body {
            Body::Block(block) => block.span,
            Body::Expression(expression) => expression.span,
        };
        self.open
            .push(Builder::new(code, file, class, result, span));
        for &symbol in parameters {
            let (slot, boxed) = self.new_slot(symbol);
            let ty = self.program.symbol_types.get(&symbol).copied();
            let store = self.stores(ty).then_some(ty);
            self.builder().parameters.push(Parameter {
                symbol,
                slot,
                boxed,
                store,
            });
        }
        match body {
            Body::Block(block) => {
                self.statements(&block.statements);
                self.emit(Op::Push(Value::Null));
            }
            Body::Expression(expression) => {
                self.statement_start(expression.span);
                self.expression(expression)
            }
        }
        self.emit(Op::Return);
        self.close()
    }

    /// Notes that a statement (or the expression of an expression body)
    /// starts at the next instruction. A statement that starts where the
    /// last one did, a block around its first statement, adds nothing.
    fn statement_start(&mut self, span: Span) {
        let pc = self.here();
        let builder = self.builder();
        if builder.statements.last().is_none_or(|last| last.pc != pc) {
            builder.statements.push(StatementStart { pc, span });
        }
    }

    /// The variables declared from now on end with `close_scope`.
    fn open_scope(&mut self) -> usize {
        self.builder().variables.len()
    }

    fn close_scope(&mut self, mark: usize) {
        let end = self.here();
        for variable in &mut self.builder().variables[mark..] {
            if variable.to == usize::MAX {
                variable.to = end;
            }
        }
    }

    /// Ends the innermost open unit and gives its number.
    fn close(&mut self) -> usize {
        let builder = self.open.pop().expect("an open unit");
        let coerces_result = builder.result.is_some_and(|result| self.coerces(result));
        let end = builder.ops.len();
        let mut variables = builder.variables;
        for variable in variables.iter_mut().filter(|v| v.to == usize::MAX) {
            variable.to = end;
        }
        let debug = DebugInfo {
            statements: builder.statements,
            locals: variables,
            captured: builder.captures.iter().map(|&(symbol, _)| symbol).collect(),
        };
        self.compiled.units.push(Unit {
            code: builder.code,
            file: builder.file,
            class: builder.class,
            result: builder.result,
            coerces_result,
            parameters: builder.parameters,
            slots: builder.slots,
            captures: builder.captures.into_iter().map(|(_, from)| from).collect(),
            ops: builder.ops,
            spans: builder.spans,
            debug,
        });
        self.compiled.units.len() - 1
    }

    // ----- The unit being compiled -----

    fn builder(&mut self) -> &mut Builder<'a> {
        self.open.last_mut().expect("an open unit")
    }

    fn file(&self) -> FileId {
        self.open.last().expect("an open unit").file
    }

    /// Writes an instruction, with the span it points at, and gives its
    /// position.
    fn emit(&mut self, op: Op) -> usize {
        let builder = self.builder();
        builder.ops.push(op);
        builder.spans.push(builder.at);
        builder.ops.len() - 1
    }

    /// The position the next instruction will have.
    fn here(&self) -> usize {
        self.open.last().expect("an open unit").ops.len()
    }

    /// Makes the jump at `position` go to the next instruction.
    fn patch(&mut self, position: usize) {
        let here = self.here();
        match &mut self.builder().ops[position] {
            Op::Jump(target)
            | Op::JumpIfFalse(target)
            | Op::JumpIfFalseOrPop(target)
            | Op::JumpIfTrueOrPop(target)
            | Op::PushHandler(target)
            | Op::CatchTest {
                otherwise: target, ..
            }
            | Op::IterNext { exit: target, .. } => *target = here,
            _ => unreachable!("only a jump is patched"),
        }
    }

    fn set_at(&mut self, span: Span) {
        self.builder().at = span;
    }

    /// Where the branches of the expression at `span` meet again. Each
    /// branch moved `at` as it went, but which branch ran is known only
    /// when the program runs, so the instructions after the join point at
    /// the whole expression: a fatal error there names the same place
    /// whichever branch ran.
    fn join(&mut self, span: Span) {
        self.set_at(span);
    }

    // ----- Variables -----

    /// A new slot for `symbol`; it lives in a cell when a lambda captures
    /// it.
    fn new_slot(&mut self, symbol: SymbolId) -> (usize, bool) {
        let boxed = self.captured.contains(&symbol);
        let builder = self.builder();
        let slot = builder.slots;
        builder.slots += 1;
        builder.locals.insert(symbol, (slot, boxed));
        // A parameter is alive from the start; a variable from the
        // instruction after its first store (`define` moves it).
        builder.variables.push(LocalVariable {
            symbol,
            slot,
            boxed,
            from: 0,
            to: usize::MAX,
        });
        (slot, boxed)
    }

    /// `count` slots no variable names: the state of a loop, the value a
    /// `switch` compares.
    fn temporary(&mut self, count: usize) -> usize {
        let builder = self.builder();
        let slot = builder.slots;
        builder.slots += count;
        slot
    }

    /// Stores the value on top in a new variable: a global at the top of
    /// the script, a slot or a cell anywhere else. Each time a declaration
    /// runs, a captured variable gets a new cell: a closure made in one
    /// round of a loop keeps that round's variable.
    fn define(&mut self, symbol: SymbolId) {
        let builder = self.open.last().expect("an open unit");
        if builder.script && builder.depth == 0 {
            if let Some(&global) = self.globals.get(&symbol) {
                self.emit(Op::SetGlobal(global));
                return;
            }
        }
        match self.new_slot(symbol) {
            (slot, true) => self.emit(Op::NewCell(slot)),
            (slot, false) => self.emit(Op::SetLocal(slot)),
        };
        let alive = self.here();
        if let Some(variable) = self.builder().variables.last_mut() {
            variable.from = alive;
        }
    }

    fn read_variable(&mut self, symbol: SymbolId) {
        let op = match self.access(symbol) {
            Access::Local(slot) => Op::GetLocal(slot),
            Access::Cell(slot) => Op::GetCell(slot),
            Access::Capture(position) => Op::GetCapture(position),
            Access::Global(global) => Op::GetGlobal(global),
        };
        self.emit(op);
    }

    fn write_variable(&mut self, symbol: SymbolId) {
        let op = match self.access(symbol) {
            Access::Local(slot) => Op::SetLocal(slot),
            Access::Cell(slot) => Op::SetCell(slot),
            Access::Capture(position) => Op::SetCapture(position),
            Access::Global(global) => Op::SetGlobal(global),
        };
        self.emit(op);
    }

    fn access(&mut self, symbol: SymbolId) -> Access {
        let depth = self.open.len() - 1;
        self.access_in(depth, symbol)
    }

    /// Where `symbol` lives for the unit `depth` of `open`: its own slot,
    /// a global, or a capture. A variable of an enclosing unit becomes a
    /// capture of this one, and of every lambda in between.
    fn access_in(&mut self, depth: usize, symbol: SymbolId) -> Access {
        if let Some(&(slot, boxed)) = self.open[depth].locals.get(&symbol) {
            return match boxed {
                true => Access::Cell(slot),
                false => Access::Local(slot),
            };
        }
        if let Some(&global) = self.globals.get(&symbol) {
            return Access::Global(global);
        }
        let captures = &self.open[depth].captures;
        if let Some(position) = captures.iter().position(|&(s, _)| s == symbol) {
            return Access::Capture(position);
        }
        assert!(depth > 0, "a variable the checker resolved is in scope");
        let from = match self.access_in(depth - 1, symbol) {
            Access::Cell(slot) => Capture::Local(slot),
            Access::Capture(position) => Capture::Capture(position),
            Access::Local(_) | Access::Global(_) => {
                unreachable!("a captured variable lives in a cell")
            }
        };
        let captures = &mut self.open[depth].captures;
        captures.push((symbol, from));
        Access::Capture(captures.len() - 1)
    }

    // ----- The checker's answers -----

    fn resolution(&self, file: FileId, span: Span) -> Option<SymbolId> {
        self.program.resolutions.get(&(file, span)).copied()
    }

    fn symbol_at(&self, span: Span) -> Option<SymbolId> {
        self.resolution(self.file(), span)
    }

    fn kind(&self, symbol: SymbolId) -> &'a SymbolKind {
        &self.program.symbol(symbol).kind
    }

    fn text(&self, span: Span) -> &'a str {
        span.text(&self.files[self.file()].source)
    }

    /// The type the checker gave the expression at `span`.
    fn type_at(&self, span: Span) -> TypeId {
        self.program
            .expression_types
            .get(&(self.file(), span))
            .copied()
            .unwrap_or(self.object)
    }

    /// The type of a written type, such as the `Box<T>` of `new Box<T>()`.
    fn written(&self, span: Span) -> TypeId {
        self.program.written_types[&(self.file(), span)]
    }

    fn type_of(&self, ty: TypeId) -> &'a Type {
        self.program.types.get(ty)
    }

    fn parameter_symbols(&self, file: FileId, parameters: &[ast::Parameter]) -> Vec<SymbolId> {
        parameters
            .iter()
            .map(|parameter| self.program.resolutions[&(file, parameter.name)])
            .collect()
    }

    /// Can a value of this type change when it is converted to it? Only an
    /// Int or a Float becoming a Float or a sized number, so only for those
    /// types, or a type parameter that may stand for one.
    fn coerces(&self, ty: TypeId) -> bool {
        let ty = self.program.types.non_null(ty);
        matches!(
            self.type_of(ty),
            Type::Float | Type::Sized(_) | Type::Parameter(_)
        )
    }

    /// Must a value stored as this type go through `Op::Store`? Only when
    /// it may be converted, or may be a struct, which is copied.
    fn stores(&self, ty: Option<TypeId>) -> bool {
        let Some(ty) = ty else {
            return true;
        };
        let ty = self.program.types.non_null(ty);
        !matches!(
            self.type_of(ty),
            Type::Int
                | Type::Bool
                | Type::Char
                | Type::String
                | Type::Range
                | Type::Type
                | Type::List(_)
                | Type::Tuple(_)
                | Type::Result(_)
                | Type::Function { .. }
                | Type::Enum(_)
                | Type::Anonymous(_)
                | Type::Error
                | Type::BuiltinError(_)
                | Type::Null
                | Type::Nothing
        )
    }
}

impl<'a> Builder<'a> {
    fn new(
        code: Code,
        file: FileId,
        class: Option<SymbolId>,
        result: Option<TypeId>,
        at: Span,
    ) -> Builder<'a> {
        Builder {
            code,
            file,
            class,
            result,
            parameters: Vec::new(),
            ops: Vec::new(),
            spans: Vec::new(),
            at,
            locals: HashMap::new(),
            slots: 0,
            captures: Vec::new(),
            statements: Vec::new(),
            variables: Vec::new(),
            scopes: Vec::new(),
            depth: 0,
            script: false,
        }
    }
}
