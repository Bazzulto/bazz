//! Phase D, flow: the rules that follow the paths through a body, in the
//! order the code can run.
//!
//! Entry point: `check_flow`, called by `check` after phase C.
//! docs/04-checker.md, "Flow analysis", explains the ideas with a diagram.
//!
//! Phases B and C look at each piece of code once, where it is written.
//! Some questions need more: is `limit` assigned *on every path* that
//! reaches this read? Can this function reach its closing `}`? The answer
//! depends on the `if`s, loops, `return`s and `try`s on the way. So this
//! phase walks every body again and carries a **state** along the walk:
//!
//! - `reachable`: can the code here run at all? After `return`, `throw`,
//!   `break` or `continue` it cannot, until the paths join again.
//! - `unassigned`: the variables that may still have no value here, on at
//!   least one path. A variable declared as `var x: Int` goes in; an
//!   assignment takes it out.
//!
//! Where paths split (`if`, a loop, `try`), each path gets a copy of the
//! state. Where they join, the states are merged by `join`: a variable may
//! be unassigned after the join if it may be unassigned on any path that
//! reaches it. A path that cannot reach the join does not count. This is
//! the classic **definite assignment analysis** of C# and Java.
//!
//! Why is a set of "maybe unassigned" variables enough, with no other
//! facts? In Bazz an assignment is a statement, not an expression. The
//! one thing inside an expression that gives a variable its value is a
//! pattern with a binding, `shape is Circle c`, and it does so only when
//! the test is true. So a condition is walked by `condition`, which gives
//! two states, one for when it is true and one for when it is false, the
//! way `&&`, `||` and `!` route them; `if` and `while` take each branch
//! with its own. That is how `c` is assigned inside
//! `if shape is Circle c { ... }` and not in its `else`.
//!
//! The rules, all from the spec:
//!
//! - E0013: a variable read before it is assigned (chapter 4), including
//!   a script variable with no value read from a declaration, and a
//!   `new T(...)` or `base(...)` whose constructor can end with a field or
//!   an auto property still unset (chapters 4 and 6); `fields.rs`.
//! - E0068: an object initializer that leaves a field with no value, now
//!   that "set by the constructor" means set on every path; `fields.rs`.
//! - E0078: a function with a result that can reach its end (chapter 4).
//! - E0079: `break` or `continue` outside a loop (chapter 5).
//! - E0080: `defer` in the script, outside every function (chapter 5).
//! - E0085: the variable of a pattern read where the pattern may not have
//!   matched (chapter 5).
//! - W0012: the first statement no path reaches (chapter 5).

mod fields;

use std::collections::{HashMap, HashSet};

use bazz_syntax::ast::{
    self, AssignOperator, BinaryOperator, Block, Expression, ExpressionKind, Item, LambdaBody,
    Member, Pattern, PropertyBody, Statement, StatementKind, StringPart, UnaryOperator,
};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::symbols::{FileId, Program, SymbolId, SymbolKind};
use crate::typecheck::report::a;
use crate::types::{Type, TypeId};
use crate::{Context, FileDiagnostic, ParsedFile, MAIN};

pub(crate) fn check_flow(files: &[ParsedFile], context: &mut Context) {
    let mut flow = Flow::new(files, &context.program);
    // First, quietly, what each constructor can leave unset: a `new` may
    // come before the class it makes, or in another file.
    flow.quiet = true;
    flow.constructors();
    flow.quiet = false;
    flow.program();
    let found = std::mem::take(&mut flow.diagnostics);
    context.diagnostics.extend(found);
}

/// What is true at one point of the walk, on every path that reaches it.
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    /// False after `return`, `throw`, `break` or `continue`: no path
    /// reaches the code here.
    reachable: bool,
    /// The variables (and, in a constructor, the fields) that may still
    /// have no value here.
    unassigned: HashSet<SymbolId>,
}

impl State {
    fn start() -> State {
        State {
            reachable: true,
            unassigned: HashSet::new(),
        }
    }

    fn unreachable() -> State {
        State::default()
    }

    /// Two paths meet. A path that cannot get here says nothing; otherwise
    /// a variable may be unassigned if it may be on either path.
    fn join(self, other: State) -> State {
        match (self.reachable, other.reachable) {
            (false, _) => other,
            (_, false) => self,
            _ => State {
                reachable: true,
                unassigned: &self.unassigned | &other.unassigned,
            },
        }
    }
}

/// A statement around the code that a jump can leave, innermost last.
enum Exit {
    /// A loop, with the state of each `break` that leaves it: those paths
    /// join the path where its condition is false.
    Loop(Vec<State>),
    /// A `finally` block. A jump out of it is E0076 (phase C).
    Finally,
}

/// The function, method, constructor, accessor, lambda or script whose
/// body is walked.
struct Frame {
    /// How messages name it: "`Area`", "this lambda", "the `get` of `Age`".
    name: String,
    /// The result a path must return, for E0078; `None` when it returns
    /// nothing, or it does not matter.
    result: Option<TypeId>,
    exits: Vec<Exit>,
    is_script: bool,
    is_lambda: bool,
    /// In a constructor: its own fields, by name, so `this.x = ...` finds
    /// them, and the states where it ends with an object made.
    fields: Vec<(String, SymbolId)>,
    ends: Vec<State>,
    is_constructor: bool,
    /// Set when a constructor calls `base(...)`; without it, the base
    /// constructor that takes nothing runs (`fields.rs`).
    base_called: bool,
}

impl Frame {
    fn new(name: String, result: Option<TypeId>) -> Frame {
        Frame {
            name,
            result,
            exits: Vec::new(),
            is_script: false,
            is_lambda: false,
            fields: Vec::new(),
            ends: Vec::new(),
            is_constructor: false,
            base_called: false,
        }
    }
}

pub(crate) struct Flow<'a> {
    files: &'a [ParsedFile],
    program: &'a Program,
    file: FileId,
    /// Every class and struct of the program, by its symbol.
    classes: HashMap<SymbolId, (FileId, &'a ast::Class)>,
    /// The fields each constructor can leave unset, by class and the
    /// position of the constructor in source order (`fields.rs`).
    leaves_unset: HashMap<(SymbolId, usize), Vec<SymbolId>>,
    state: State,
    frames: Vec<Frame>,
    /// The frame each tracked variable is declared in, so a read from a
    /// lambda can say the lambda is made before the variable has a value.
    declared_in: HashMap<SymbolId, usize>,
    diagnostics: Vec<FileDiagnostic>,
    /// True while the constructors are walked the first time, only to fill
    /// `leaves_unset`: nothing is reported then.
    quiet: bool,
    /// The variables of the script declared with no value. The script may
    /// not have assigned them yet when a function runs, so every
    /// declaration body starts with them unassigned.
    script_unvalued: HashSet<SymbolId>,
    /// The class whose members are walked, for `base(...)`.
    class: Option<SymbolId>,
    /// What last made the state unreachable, for W0012: "`return`",
    /// "`throw`", ...
    cause: &'static str,
    /// The variables that `is` tests bind, with the test, for E0085.
    bindings: HashMap<SymbolId, Span>,
}

impl<'a> Flow<'a> {
    fn new(files: &'a [ParsedFile], program: &'a Program) -> Flow<'a> {
        let mut classes = HashMap::new();
        for (file, parsed) in files.iter().enumerate() {
            for item in &parsed.ast.items {
                if let Item::Class(class) = item {
                    if let Some(&symbol) = program.resolutions.get(&(file, class.name)) {
                        classes.insert(symbol, (file, class));
                    }
                }
            }
        }
        Flow {
            files,
            program,
            file: 0,
            classes,
            leaves_unset: HashMap::new(),
            state: State::start(),
            frames: Vec::new(),
            declared_in: HashMap::new(),
            diagnostics: Vec::new(),
            quiet: false,
            script_unvalued: HashSet::new(),
            class: None,
            cause: "`return`",
            bindings: HashMap::new(),
        }
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        if !self.quiet {
            self.diagnostics.push(FileDiagnostic {
                file: self.file,
                diagnostic,
            });
        }
    }

    fn text(&self, span: Span) -> &'a str {
        span.text(&self.files[self.file].source)
    }

    fn symbol_at(&self, span: Span) -> Option<SymbolId> {
        self.program.resolutions.get(&(self.file, span)).copied()
    }

    fn type_of(&self, span: Span) -> Option<&'a Type> {
        let ty = self.program.expression_types.get(&(self.file, span))?;
        Some(self.program.types.get(*ty))
    }

    /// The type written at `ty`, when it is a result someone must return:
    /// not nothing, and not a type phase C could not work out.
    fn must_return(&self, ty: Option<TypeId>) -> Option<TypeId> {
        ty.filter(|&ty| !matches!(self.program.types.get(ty), Type::Nothing | Type::Unknown))
    }

    fn written(&self, ty: &ast::Type) -> Option<TypeId> {
        self.program
            .written_types
            .get(&(self.file, ty.span))
            .copied()
    }

    /// The state a declaration body starts from: every path reaches it,
    /// and only the script's variables with no value may be unassigned.
    fn fresh(&self) -> State {
        State {
            reachable: true,
            unassigned: self.script_unvalued.clone(),
        }
    }

    fn frame(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("a frame")
    }

    // ----- Declarations -----

    /// The whole program: the script of `main.bazz`, then every body of
    /// every declaration, each with a fresh state.
    fn program(&mut self) {
        for (file, parsed) in self.files.iter().enumerate() {
            self.file = file;
            if parsed.path != MAIN {
                continue;
            }
            self.state = State::start();
            self.frames.push(Frame {
                is_script: true,
                ..Frame::new("the script".into(), None)
            });
            self.statements(parsed.ast.items.iter().filter_map(|item| match item {
                Item::Statement(statement) => Some(statement),
                _ => None,
            }));
            self.frames.pop();
        }
        for (file, parsed) in self.files.iter().enumerate() {
            self.file = file;
            for item in &parsed.ast.items {
                match item {
                    Item::Function(function) => self.function(function),
                    Item::Class(class) => self.class(class),
                    Item::Enum(declaration) => {
                        for value in declaration.values.iter().filter_map(|v| v.value.as_ref()) {
                            self.detached(value);
                        }
                        for method in &declaration.methods {
                            self.function(method);
                        }
                    }
                    Item::Interface(_) | Item::Statement(_) => {}
                }
            }
        }
    }

    /// An expression outside any body, such as the initial value of a
    /// field: only the lambdas in it have flow to check.
    fn detached(&mut self, value: &Expression) {
        self.state = self.fresh();
        self.frames.push(Frame::new("this value".into(), None));
        self.expression(value);
        self.frames.pop();
    }

    fn function(&mut self, function: &ast::Function) {
        let Some(body) = &function.body else {
            return;
        };
        let result = function.result.as_ref().and_then(|ty| self.written(ty));
        let name = format!("`{}`", self.text(function.name));
        self.body(Frame::new(name, self.must_return(result)), body);
    }

    /// Walks `body` as the whole body of `frame`, from a fresh state, and
    /// checks what its end needs. Gives back the frame, for a constructor.
    fn body(&mut self, frame: Frame, body: &Block) -> Frame {
        self.state = self.fresh();
        self.frames.push(frame);
        self.block(body);
        self.end(body);
        self.frames.pop().expect("the frame pushed")
    }

    /// The closing `}` of a body. A path that reaches it returns nothing,
    /// which is E0078 when there is a result to return; in a constructor,
    /// it is a path where the object is made.
    fn end(&mut self, body: &Block) {
        if !self.state.reachable {
            return;
        }
        let state = self.state.clone();
        let frame = self.frame();
        if frame.is_constructor {
            frame.ends.push(state);
        }
        let Some(result) = frame.result else {
            return;
        };
        let name = frame.name.clone();
        let shown = self.program.types.display(result, self.program);
        let closing = Span::new(body.span.end.saturating_sub(1), body.span.end);
        self.report(
            Diagnostic::error(
                "E0078",
                format!("{name} does not return a value on every path"),
                closing,
                "a path reaches this `}` without a `return`",
            )
            .with_help(format!(
                "return {} at the end of every path, or `throw` where there is no value to give",
                a(&shown)
            )),
        );
    }

    fn class(&mut self, class: &'a ast::Class) {
        let symbol = self.symbol_at(class.name);
        self.class = symbol;
        let mut constructors = 0;
        for member in &class.members {
            match member {
                Member::Field(field) => {
                    if let Some(value) = &field.value {
                        self.detached(value);
                    }
                }
                Member::Method(method) => self.function(method),
                Member::Constructor(constructor) => {
                    self.constructor(symbol, class, constructors, constructor);
                    constructors += 1;
                }
                Member::Property(ast::Property { name, ty, body, .. }) => {
                    let name = format!("the `get` of `{}`", self.text(*name));
                    self.accessors(name, ty, body);
                }
                Member::Indexer(indexer) => {
                    let name = "the `get` of the indexer".to_string();
                    self.accessors(name, &indexer.ty, &indexer.body);
                }
                Member::Const(constant) => self.detached(&constant.value),
            }
        }
        // A class with no constructor has one that runs the base
        // constructor that takes nothing.
        if constructors == 0 {
            self.implicit_base(class.name);
        }
        self.class = None;
    }

    /// The accessors of a property or an indexer: a `get` returns a value
    /// on every path, a `set` returns nothing.
    fn accessors(&mut self, name: String, ty: &ast::Type, body: &PropertyBody) {
        match body {
            PropertyBody::Expression(value) => self.detached(value),
            PropertyBody::Accessors { get, set } => {
                if let Some(body) = get.as_ref().and_then(|get| get.body.as_ref()) {
                    let result = self.must_return(self.written(ty));
                    self.body(Frame::new(name, result), body);
                }
                if let Some(body) = set.as_ref().and_then(|set| set.body.as_ref()) {
                    self.body(Frame::new("the `set`".into(), None), body);
                }
            }
        }
    }

    // ----- Statements -----

    fn block(&mut self, block: &Block) {
        self.statements(&block.statements);
    }

    /// Statements one after the other. The first one that no path reaches
    /// gets W0012; the ones after it are unreachable for the same reason,
    /// and so is a block that starts unreachable, so neither is reported
    /// again.
    fn statements<'s>(&mut self, list: impl IntoIterator<Item = &'s Statement>) {
        let mut warned = !self.state.reachable;
        for statement in list {
            if !warned && !self.state.reachable {
                warned = true;
                self.unreachable_code(statement);
            }
            self.statement(statement);
        }
    }

    /// W0012: a statement that comes after a `return`, a `throw`, a
    /// `break`, a `continue` or an endless `while true`.
    fn unreachable_code(&mut self, statement: &Statement) {
        let source = &self.files[self.file].source;
        // The first line is enough to point at a statement.
        let line_end = source[statement.span.start..statement.span.end]
            .find('\n')
            .map_or(statement.span.end, |at| statement.span.start + at);
        let span = Span::new(statement.span.start, line_end);
        let cause = self.cause;
        self.report(
            Diagnostic::warning(
                "W0012",
                "this code is never reached",
                span,
                format!("no path gets past {cause} before it"),
            )
            .with_help(format!("remove it, or move it before {cause}")),
        );
    }

    fn statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Var { names, value, .. } => {
                if let Some(value) = value {
                    self.expression(value);
                }
                for &name in names {
                    let Some(symbol) = self.symbol_at(name) else {
                        continue;
                    };
                    // A `var` in a loop is a new variable each round, so
                    // it starts unassigned even if the last round set it.
                    match value {
                        Some(_) => self.state.unassigned.remove(&symbol),
                        None => {
                            if self.frames.len() == 1 && self.frames[0].is_script {
                                self.script_unvalued.insert(symbol);
                            }
                            self.declared_in.insert(symbol, self.frames.len() - 1);
                            self.state.unassigned.insert(symbol)
                        }
                    };
                }
            }
            StatementKind::Const(constant) => self.expression(&constant.value),
            StatementKind::Assign {
                target,
                operator,
                value,
            } => {
                self.target(target, *operator);
                self.expression(value);
                self.assigned(target);
            }
            StatementKind::Expression(value) => self.expression(value),
            StatementKind::Defer(value) => {
                if self.frame().is_script {
                    self.report(
                        Diagnostic::error(
                            "E0080",
                            "`defer` is used outside a function",
                            statement.span,
                            "the script has no function to return from",
                        )
                        .with_help(
                            "move it into a function, or make the call at the end of the script",
                        ),
                    );
                }
                self.expression(value);
            }
            StatementKind::If {
                condition,
                then_block,
                else_branch,
            } => {
                let (when_true, when_false) = self.condition(condition);
                self.state = when_true;
                self.block(then_block);
                let after_then = std::mem::replace(&mut self.state, when_false);
                if let Some(else_branch) = else_branch {
                    self.statement(else_branch);
                }
                let after_else = std::mem::take(&mut self.state);
                self.state = after_then.join(after_else);
            }
            StatementKind::While { condition, body } => {
                let (when_true, when_false) = self.condition(condition);
                self.state = when_true;
                // `while true` never stops by its condition: only a
                // `break` gets past it.
                let endless = always_true(condition);
                let when_false = match endless {
                    true => State::unreachable(),
                    false => when_false,
                };
                self.loop_body(body, when_false);
                if endless && !self.state.reachable {
                    self.cause = "the `while true`, which has no `break`,";
                }
            }
            StatementKind::For { iterable, body, .. } => {
                self.expression(iterable);
                // The body may run zero times.
                let when_done = self.state.clone();
                self.loop_body(body, when_done);
            }
            StatementKind::Return(values) => {
                for value in values {
                    self.expression(value);
                }
                // A `return` out of a `finally` is E0076 (phase C): it is not
                // taken as the end of the path, so no warning follows it.
                if self
                    .frame()
                    .exits
                    .iter()
                    .any(|exit| matches!(exit, Exit::Finally))
                {
                    return;
                }
                if self.state.reachable && self.makes_object(values) {
                    let state = self.state.clone();
                    self.frame().ends.push(state);
                }
                self.leave("the `return`");
            }
            StatementKind::Block(block) => self.block(block),
            StatementKind::Break => {
                self.jump(statement.span, "`break`", true);
                self.cause = "the `break`";
            }
            StatementKind::Continue => {
                self.jump(statement.span, "`continue`", false);
                self.cause = "the `continue`";
            }
            StatementKind::Throw(value) => {
                if let Some(value) = value {
                    self.expression(value);
                }
                self.leave("the `throw`");
            }
            StatementKind::Try {
                body,
                catches,
                finally,
            } => self.try_statement(body, catches, finally.as_ref()),
            StatementKind::Import(_) => {}
        }
    }

    /// The path ends here, with `cause`.
    fn leave(&mut self, cause: &'static str) {
        if self.state.reachable {
            self.cause = cause;
        }
        self.state = State::unreachable();
    }

    /// The body of a loop. Every round starts with at least what the first
    /// one knows: an assignment only ever takes a variable out of
    /// `unassigned`, so a later round can only know more. One walk of the
    /// body, from the state before the loop, is therefore enough. After the
    /// loop come the path where it stops by itself (`when_done`) and the
    /// paths of its `break`s.
    fn loop_body(&mut self, body: &Block, when_done: State) {
        self.frame().exits.push(Exit::Loop(Vec::new()));
        self.block(body);
        let Some(Exit::Loop(breaks)) = self.frame().exits.pop() else {
            unreachable!("the loop pushed above");
        };
        self.state = breaks.into_iter().fold(when_done, State::join);
    }

    /// `break` and `continue`. Outside a loop of this function they are
    /// E0079; a jump out of a `finally` is E0076, reported by phase C.
    fn jump(&mut self, span: Span, what: &str, is_break: bool) {
        let state = std::mem::replace(&mut self.state, State::unreachable());
        let frame = self.frames.last_mut().expect("a frame");
        // The innermost loop or `finally`: a jump goes to the first one.
        let innermost = frame.exits.last_mut().map(|exit| match exit {
            Exit::Loop(breaks) => Some(breaks),
            Exit::Finally => None,
        });
        match innermost {
            Some(Some(breaks)) => {
                if is_break && state.reachable {
                    breaks.push(state);
                }
            }
            // A jump out of a `finally` is E0076 (phase C): the path is
            // taken to go on, so no warning follows it.
            Some(None) => self.state = state,
            None => {
                let help = match frame.is_lambda {
                    true => "a lambda is a function of its own, and the loop around it is not its loop; use `return` to leave the lambda",
                    false => "use it inside a `for` or a `while`; to leave a function early, use `return`",
                };
                self.report(
                    Diagnostic::error(
                        "E0079",
                        format!("{what} is not inside a loop"),
                        span,
                        "there is no `for` or `while` around it",
                    )
                    .with_help(help),
                );
            }
        }
    }

    /// `try`, `catch` and `finally` (spec chapter 10).
    ///
    /// An exception can leave the `try` block at any point, even before
    /// its first assignment. So a `catch` and the `finally` start from the
    /// state *before* the `try`: a variable assigned only in the `try`
    /// block is not assigned there. After the statement come the paths that
    /// end the block or a `catch` normally, plus what the `finally` assigns,
    /// since it runs on all of them.
    fn try_statement(&mut self, body: &Block, catches: &[ast::Catch], finally: Option<&Block>) {
        let before = self.state.clone();
        let marks = self.pending();
        self.block(body);
        let mut normal = std::mem::replace(&mut self.state, before.clone());
        for catch in catches {
            self.state = before.clone();
            self.block(&catch.body);
            normal = normal.join(std::mem::take(&mut self.state));
        }
        let Some(finally) = finally else {
            self.state = normal;
            return;
        };
        self.state = before.clone();
        self.frame().exits.push(Exit::Finally);
        self.block(finally);
        self.frame().exits.pop();
        let after_finally = std::mem::take(&mut self.state);
        // The `return`s and `break`s inside the `try` go through the
        // `finally` too: they get what it assigns, or, when it never ends,
        // they never get where they were going.
        let gained: HashSet<SymbolId> = before
            .unassigned
            .difference(&after_finally.unassigned)
            .copied()
            .collect();
        self.through_finally(&marks, after_finally.reachable, &gained);
        self.state = match after_finally.reachable {
            false => State::unreachable(),
            true => {
                for symbol in &gained {
                    normal.unassigned.remove(symbol);
                }
                normal
            }
        };
    }

    /// How many jumps each loop of this frame, and its list of ends, hold
    /// now: the ones added later are the jumps a `try` makes.
    fn pending(&mut self) -> (Vec<usize>, usize) {
        let frame = self.frame();
        let loops = frame
            .exits
            .iter()
            .map(|exit| match exit {
                Exit::Loop(breaks) => breaks.len(),
                Exit::Finally => 0,
            })
            .collect();
        (loops, frame.ends.len())
    }

    fn through_finally(
        &mut self,
        marks: &(Vec<usize>, usize),
        arrives: bool,
        gained: &HashSet<SymbolId>,
    ) {
        let frame = self.frame();
        let mut lists: Vec<(&mut Vec<State>, usize)> = frame
            .exits
            .iter_mut()
            .zip(&marks.0)
            .filter_map(|(exit, &mark)| match exit {
                Exit::Loop(breaks) => Some((breaks, mark)),
                Exit::Finally => None,
            })
            .collect();
        lists.push((&mut frame.ends, marks.1));
        for (list, mark) in lists {
            if !arrives {
                list.truncate(mark);
                continue;
            }
            for state in &mut list[mark..] {
                for symbol in gained {
                    state.unassigned.remove(symbol);
                }
            }
        }
    }

    /// The left side of an assignment, before the value: what it reads.
    /// `x = v` reads nothing, `x += v` reads `x`, `a.b = v` reads `a`.
    fn target(&mut self, target: &Expression, operator: AssignOperator) {
        match &target.kind {
            ExpressionKind::Name if operator != AssignOperator::Assign => self.read(target.span),
            ExpressionKind::Name => {}
            ExpressionKind::Member { object, .. } => self.expression(object),
            ExpressionKind::Index { object, index } => {
                self.expression(object);
                self.expression(index);
            }
            _ => self.expression(target),
        }
    }

    /// After `target = value`: the variable, or the field of the object
    /// being built, has a value.
    fn assigned(&mut self, target: &Expression) {
        let symbol = match &target.kind {
            ExpressionKind::Name => self.symbol_at(target.span),
            ExpressionKind::Member { object, name }
                if matches!(object.kind, ExpressionKind::This) =>
            {
                let text = self.text(*name);
                let frame = self.frames.last().expect("a frame");
                frame
                    .fields
                    .iter()
                    .find(|(field, _)| field == text)
                    .map(|&(_, symbol)| symbol)
            }
            _ => None,
        };
        if let Some(symbol) = symbol {
            self.state.unassigned.remove(&symbol);
        }
    }

    // ----- Expressions -----

    /// An expression only reads, and its lambdas are bodies of their own.
    /// The one exception is a pattern's binding, assigned where its test
    /// is true: `&&`, `||` and `is` go through `condition`, and the state
    /// after them is the join of both ways out.
    fn expression(&mut self, value: &Expression) {
        match &value.kind {
            ExpressionKind::Binary {
                operator: BinaryOperator::And | BinaryOperator::Or,
                ..
            }
            | ExpressionKind::Is { .. } => {
                let (when_true, when_false) = self.condition(value);
                self.state = when_true.join(when_false);
            }
            ExpressionKind::Name => self.read(value.span),
            ExpressionKind::Lambda { body, .. } => self.lambda(value, body),
            ExpressionKind::String(parts) => {
                for part in parts {
                    if let StringPart::Interpolation(inner) = part {
                        self.expression(inner);
                    }
                }
            }
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Call {
                callee, arguments, ..
            } => {
                self.expression(callee);
                self.expressions(arguments);
                if matches!(callee.kind, ExpressionKind::Base) {
                    self.base_call(callee.span);
                }
            }
            ExpressionKind::Member { object, .. } => self.expression(object),
            ExpressionKind::Index { object, index } => {
                self.expression(object);
                self.expression(index);
            }
            ExpressionKind::List(items) | ExpressionKind::Tuple(items) => self.expressions(items),
            ExpressionKind::New { ty, arguments } => {
                self.expressions(arguments);
                self.new_object(ty, arguments, value.span);
            }
            ExpressionKind::Initializer { ty, fields } => {
                for field in fields {
                    self.expression(&field.value);
                }
                self.initializer(ty, fields);
            }
            ExpressionKind::AnonymousObject(fields) | ExpressionKind::DynamicObject(fields) => {
                for field in fields {
                    self.expression(&field.value);
                }
            }
            ExpressionKind::Parenthesized(inner) | ExpressionKind::Try(inner) => {
                self.expression(inner)
            }
            // The arms of a `switch` cannot assign either, so which arm
            // runs, and whether the enum is open or closed, does not change
            // the state; phase C checks that the arms cover the values
            // (W0011, E0077).
            // An arm's binding is assigned in its arm, the only place that
            // sees it; its guard may bind more, for its value.
            ExpressionKind::Switch { subject, arms } => {
                self.expression(subject);
                let after_subject = self.state.clone();
                for arm in arms {
                    if let Pattern::Value(pattern) = &arm.pattern {
                        self.expression(pattern);
                    }
                    if let Some(guard) = &arm.guard {
                        self.state = self.condition(guard).0;
                    }
                    self.expression(&arm.value);
                    self.state = after_subject.clone();
                }
            }
            ExpressionKind::Integer(_)
            | ExpressionKind::Float(_)
            | ExpressionKind::Char(_)
            | ExpressionKind::Bool(_)
            | ExpressionKind::Null
            | ExpressionKind::This
            | ExpressionKind::Base
            | ExpressionKind::TypeName(_)
            | ExpressionKind::Error => {}
        }
    }

    /// Walks a condition and returns the states when it is true and when
    /// it is false. Only `&&`, `||`, `!`, parentheses and `is` make them
    /// differ. A variable bound by a test that a path skips (the right of
    /// an `&&` that stopped early) stays unassigned on that path.
    fn condition(&mut self, condition: &Expression) -> (State, State) {
        match &condition.kind {
            ExpressionKind::Parenthesized(inner) => self.condition(inner),
            ExpressionKind::Unary {
                operator: UnaryOperator::Not,
                operand,
            } => {
                let (when_true, when_false) = self.condition(operand);
                (when_false, when_true)
            }
            ExpressionKind::Binary {
                operator: operator @ (BinaryOperator::And | BinaryOperator::Or),
                left,
                right,
            } => {
                let (left_true, left_false) = self.condition(left);
                let and = *operator == BinaryOperator::And;
                let (mut skipped, go_on) = match and {
                    true => (left_false, left_true),
                    false => (left_true, left_false),
                };
                self.state = go_on;
                let (right_true, right_false) = self.condition(right);
                if skipped.reachable {
                    skipped.unassigned.extend(self.bound_in(right));
                }
                match and {
                    true => (right_true, skipped.join(right_false)),
                    false => (skipped.join(right_true), right_false),
                }
            }
            ExpressionKind::Is { value, pattern } => {
                self.expression(value);
                let when_true = self.state.clone();
                let mut when_false = self.state.clone();
                if let Pattern::Type {
                    binding: Some(name),
                    ..
                } = pattern.as_ref()
                {
                    if let Some(symbol) = self.symbol_at(*name) {
                        self.bindings.insert(symbol, condition.span);
                        if when_false.reachable {
                            when_false.unassigned.insert(symbol);
                        }
                    }
                }
                (when_true, when_false)
            }
            _ => {
                self.expression(condition);
                (self.state.clone(), self.state.clone())
            }
        }
    }

    /// The variables the `is` tests in an expression bind, outside its
    /// lambdas and its `switch` arms, which are scopes of their own.
    fn bound_in(&self, value: &Expression) -> Vec<SymbolId> {
        let mut found = Vec::new();
        let mut stack = vec![value];
        while let Some(value) = stack.pop() {
            match &value.kind {
                ExpressionKind::Is { value, pattern } => {
                    stack.push(value);
                    if let Pattern::Type {
                        binding: Some(name),
                        ..
                    } = pattern.as_ref()
                    {
                        found.extend(self.symbol_at(*name));
                    }
                }
                ExpressionKind::Binary { left, right, .. } => stack.extend([&**left, &**right]),
                ExpressionKind::Unary { operand, .. } => stack.push(operand),
                ExpressionKind::Parenthesized(inner) => stack.push(inner),
                _ => {}
            }
        }
        found
    }

    fn expressions(&mut self, values: &[Expression]) {
        for value in values {
            self.expression(value);
        }
    }

    /// E0013: a name that reads a variable that may have no value here.
    /// It is reported once: after that, the variable counts as assigned,
    /// so one mistake does not make a message at every later read.
    fn read(&mut self, span: Span) {
        let Some(symbol) = self.symbol_at(span) else {
            return;
        };
        if !self.state.reachable || !self.state.unassigned.contains(&symbol) {
            return;
        }
        if !matches!(self.program.symbol(symbol).kind, SymbolKind::Variable) {
            return;
        }
        self.state.unassigned.remove(&symbol);
        let name = self.text(span);
        if let Some(&test) = self.bindings.get(&symbol) {
            let test = self.text(test);
            self.report(
                Diagnostic::error(
                    "E0085",
                    format!("`{name}` is read where `{test}` may be false"),
                    span,
                    format!("`{name}` has a value only where the test is true"),
                )
                .with_help(format!(
                    "use `{name}` where the test is true: in the block of `if {test} {{ ... }}`, or after `&&` in the same condition"
                )),
            );
            return;
        }
        let from_declaration = !self.frames[0].is_script;
        if from_declaration && self.script_unvalued.contains(&symbol) {
            let example = self.example_for(symbol);
            self.report(
                Diagnostic::error(
                    "E0013",
                    format!("`{name}` is read before it is assigned"),
                    span,
                    format!("`{name}` is a variable of the script with no value where it is declared"),
                )
                .with_help(format!(
                    "the script may not have assigned it yet when this runs: declare it with a value, `var {name} = {example}`"
                )),
            );
            return;
        }
        let captured = self
            .declared_in
            .get(&symbol)
            .is_some_and(|&frame| frame < self.frames.len() - 1);
        let label = match captured {
            true => format!("`{name}` has no value yet where this lambda is made"),
            false => format!("`{name}` has no value yet"),
        };
        let example = self.example_for(symbol);
        self.report(
            Diagnostic::error(
                "E0013",
                format!("`{name}` is read before it is assigned"),
                span,
                label,
            )
            .with_help(format!(
                "assign it first, for example `{name} = {example}`, or declare it with a value: `var {name} = {example}`"
            )),
        );
    }

    fn example_for(&self, symbol: SymbolId) -> &'static str {
        self.program
            .symbol_types
            .get(&symbol)
            .and_then(|&ty| example_value(self.program.types.get(ty)))
            .unwrap_or("...")
    }

    /// A lambda is a function of its own: it has its own `return`s and
    /// loops. It may run whenever it is called, later, so what it reads
    /// from around it must have a value where the lambda is made: its body
    /// starts from the state of that point. What it assigns is not known
    /// to have happened after it, so the state goes back when it ends.
    fn lambda(&mut self, lambda: &Expression, body: &LambdaBody) {
        let saved = self.state.clone();
        let result = match self.type_of(lambda.span) {
            Some(Type::Function { result, .. }) => self.must_return(Some(*result)),
            _ => None,
        };
        self.frames.push(Frame {
            is_lambda: true,
            ..Frame::new("this lambda".into(), result)
        });
        match body {
            LambdaBody::Expression(value) => self.expression(value),
            LambdaBody::Block(block) => {
                self.block(block);
                self.end(block);
            }
        }
        self.frames.pop();
        self.state = saved;
    }
}

/// `true`, or `(true)`: a condition that never stops a `while`.
fn always_true(condition: &Expression) -> bool {
    match &condition.kind {
        ExpressionKind::Bool(value) => *value,
        ExpressionKind::Parenthesized(inner) => always_true(inner),
        _ => false,
    }
}

/// A value to show in the help of E0013, for a variable of type `ty`.
fn example_value(ty: &Type) -> Option<&'static str> {
    match ty {
        Type::Int => Some("0"),
        Type::Float => Some("0.0"),
        Type::Bool => Some("false"),
        Type::String => Some("\"\""),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
