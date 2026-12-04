//! The instruction set of the virtual machine: what the compiler
//! (`compiler.rs`) writes and the loop (`run.rs`) reads.
//!
//! Entry points: `Op`, one instruction; `Unit`, the instructions of one
//! function, method, constructor, accessor, lambda or initial value;
//! `Compiled`, every unit of a program and where to find each one.
//! docs/06-vm.md explains the design with diagrams.
//!
//! # A stack machine
//!
//! Most instructions take their operands from the top of a stack of values
//! and leave their result there. `a + b * c` becomes:
//!
//! ```text
//! GetLocal 0        a
//! GetLocal 1        a b
//! GetLocal 2        a b c
//! Binary Multiply   a (b*c)
//! Binary Add        (a+b*c)
//! ```
//!
//! No instruction names a register or a temporary, so the compiler never
//! has to choose where a value goes: it is always the top of the stack.
//! That is why this design is the classic one for teaching, and why
//! CPython, the JVM and Lua's first versions use it.
//!
//! # Frames on the same stack
//!
//! A call does not get a stack of its own. Its variables are *slots* on the
//! one value stack, from the frame's `base` up; the values its expressions
//! work on go above them. The compiler numbers the slots, so a variable is
//! read with `GetLocal 3` and never looked up by name.
//!
//! # The checker still did the thinking
//!
//! An instruction carries the answers of the checker: the symbol a name
//! is, the type an expression has, the constructor a `new` chose. Types
//! that mention a type parameter, such as `List<T>`, are filled in while
//! the program runs (`Machine::concrete`): one unit serves every `T`.

use std::collections::HashMap;

use bazz_check::symbols::{FileId, SymbolId};
use bazz_check::types::TypeId;
use bazz_syntax::ast::BinaryOperator;
use bazz_syntax::span::Span;

use super::Code;
use crate::value::Value;

/// One instruction. "Pops" and "pushes" are about the value stack;
/// `[a, b]` names the operands from the deepest to the top.
#[derive(Clone, Debug)]
pub(crate) enum Op {
    // ----- Values -----
    /// Pushes a value known when compiling: a number, a Bool, a Char,
    /// `null`, an enum value, a function.
    Push(Value),
    /// Pushes an integer literal whose type mentions a type parameter: a
    /// sized number or an Int, decided by the running type argument.
    Integer(i128, TypeId),
    /// Pushes this type, with the running type arguments filled in: the
    /// `Point` of `typeof(Point)`, the `Box<T>` of `typeof(Box<T>)`.
    TypeValue(TypeId),
    /// Pushes the type this type parameter stands for here: `typeof(T)`.
    BoundType(SymbolId),

    // ----- The stack itself -----
    Pop,
    Dup,
    Swap,
    /// Pushes a copy of the value `n` places below the top (`Pick 0` is
    /// `Dup`).
    Pick(usize),

    // ----- Variables -----
    GetLocal(usize),
    /// Pops into a slot.
    SetLocal(usize),
    /// Pops a value into a new *cell* in this slot: a variable a lambda
    /// captures lives in a cell on the heap, so the lambda and the code
    /// around it share it. A new cell each time the declaration runs is
    /// what gives each round of a loop its own variable.
    NewCell(usize),
    GetCell(usize),
    SetCell(usize),
    /// The cells the running lambda captured, by position.
    GetCapture(usize),
    SetCapture(usize),
    /// The variables of the script, which every function sees.
    GetGlobal(usize),
    SetGlobal(usize),
    /// Pushes the object the method, constructor or accessor runs on.
    This,
    /// Pops a value and pushes it ready to be stored: an Int becomes a
    /// Float where a Float is expected, and a struct is copied.
    Store(StoreAs),
    /// An Int or a Float on top becomes the number type the checker gave
    /// the expression: `200` where a Byte is expected is a Byte.
    Coerce(TypeId),

    // ----- Members -----
    /// A top-level or class constant, computed the first time.
    Constant(SymbolId),
    /// A `static` field, its initial value computed the first time.
    StaticField(SymbolId),
    /// A `static` property.
    StaticProperty(SymbolId),
    /// `[receiver]`: a field, a property (with virtual dispatch) or a
    /// method taken as a value, of the receiver.
    ReadMember(SymbolId),
    /// `[receiver]`: `receiver.name` where what it means depends on the
    /// value: a member of an object, a field of an anonymous object, a
    /// library method taken as a value, or a library property.
    Member(Box<MemberInfo>),
    /// `base.name`: the base class's own member, never an override.
    BaseMember(Box<MemberInfo>),
    /// `Type.name`, a static member reached through a type or a namespace.
    StaticMember(Box<MemberInfo>, Owner),
    /// `[receiver, value]`, or `[value]` for a static member.
    WriteMember {
        member: SymbolId,
        receiver: bool,
    },
    /// `[receiver]`: a field of an anonymous object.
    AnonymousField(Box<str>),
    /// `[receiver, value]`.
    SetAnonymousField(Box<str>),
    /// `[object, index]`: an element of a List, a Char of a String, or an
    /// indexer.
    Index(Span),
    /// `[object, index, value]`.
    SetIndex(Span),

    // ----- Operators -----
    Not,
    Negate(Span),
    /// `[left, right]`: every binary operator but `&&` and `||`, which
    /// jump instead (`JumpIfFalseOrPop`, `JumpIfTrueOrPop`).
    Binary(BinaryOperator, Span),
    /// `[value, pattern]`: does an arm of a `switch` match?
    Equals(Span),
    /// `[value]`: no arm matched; throws.
    NoArm(Span),
    /// `[value]`: the type the value has while the program runs.
    DynamicType,
    /// `[value]`: does a type pattern for this type match the value? Pops
    /// it and pushes a Bool (`Machine::is_instance`).
    IsType(TypeId),

    // ----- Making values -----
    /// `[value]`: its text, as a String, for an interpolation.
    ToText(Span),
    /// Joins text pieces and the Strings below on the stack, one per
    /// `Piece::Value`, into one String.
    Concat(Box<[Piece]>),
    /// `[items...]`: a List, tuple or anonymous object of this type, from
    /// the top `n` values.
    MakeList(usize, TypeId),
    MakeTuple(usize, TypeId),
    MakeAnonymous(usize, TypeId),
    /// `[values...]`: the tuple a `return a, b` gives, of the type the
    /// function declares.
    MakeReturnTuple(usize),
    /// `[tuple]`: one of its items.
    TupleItem(usize),
    /// Makes a closure of this unit: it captures the cells its unit lists
    /// (`Unit::captures`), `this` and the running type arguments.
    Closure(usize, TypeId),
    /// `[arguments...]`: `new C(...)`.
    New(Box<NewInfo>),
    /// `new C { ... }`: an object built by the constructor that takes
    /// nothing; `WriteMember` sets the fields after.
    Initializer(TypeId),

    // ----- Jumps -----
    Jump(usize),
    /// Pops a Bool and jumps when it is false.
    JumpIfFalse(usize),
    /// `&&` and `||`: jumps keeping the value when it decides the result,
    /// pops it otherwise.
    JumpIfFalseOrPop(usize),
    JumpIfTrueOrPop(usize),
    /// `[iterable]`: starts a `for` in two slots from `slot`: what it goes
    /// over (or the enumerator of a class), and how far it got.
    IterStart {
        slot: usize,
        span: Span,
    },
    /// Pushes the next element, or jumps to `exit` when there is none.
    /// With `pair`, pushes two values for `for k, v in ...`: the position
    /// and the element over a List, the two parts of a pair otherwise.
    IterNext {
        slot: usize,
        exit: usize,
        pair: bool,
        span: Span,
    },

    // ----- Calls -----
    Call(Box<CallInfo>),
    /// Pops the result and leaves the function.
    Return,

    // ----- Exceptions -----
    /// From here on, an exception jumps to `target` (`run.rs`, `unwind`)
    /// with the stack as it is now.
    PushHandler(usize),
    PopHandler,
    /// `[error]`: `throw error`.
    Throw(Span),
    /// `throw` alone: the exception the running `catch` caught.
    ThrowCaught,
    /// Does the exception in flight fit this `catch` type? If not, jump.
    CatchTest {
        ty: TypeId,
        otherwise: usize,
    },
    /// Takes the exception in flight: it becomes the one being caught, and
    /// its Error object is pushed.
    Catch,
    /// The `catch` block is over.
    PopCaught,
    /// The exception in flight goes on, with the trace it had.
    Rethrow,
    /// `[value]`: the result of a `try` expression whose code gave a value.
    TryValue {
        ty: TypeId,
        inner: TypeId,
    },
    /// The result of a `try` expression whose code threw: the exception in
    /// flight becomes an Error in it.
    TryError(TypeId),
}

/// The type a value is stored as (`Op::Store`), as the checker wrote it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum StoreAs {
    /// The declared type of a variable, as written.
    Declared(Option<TypeId>),
    /// The element of this List type, with the running type arguments.
    Element(TypeId),
    /// Item `n` of this tuple type.
    Item(TypeId, usize),
    /// Field `n` of this anonymous type.
    Field(TypeId, usize),
    /// Item `n` of the tuple the running function returns.
    ReturnItem(usize),
}

/// A piece of an interpolated String.
#[derive(Clone, Debug)]
pub(crate) enum Piece {
    Text(Box<str>),
    /// The next String below on the stack, made by `ToText`.
    Value,
}

/// The owner of a static member: a type, or a type parameter, `T.Parse`,
/// which names a different type in each call.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Owner {
    Symbol(SymbolId),
    Parameter(SymbolId),
}

/// A member read whose meaning is settled when the program runs.
#[derive(Clone, Debug)]
pub(crate) struct MemberInfo {
    /// The member the checker resolved; `None` for a member of the library
    /// or of an anonymous type.
    pub(crate) member: Option<SymbolId>,
    pub(crate) name: Box<str>,
    /// The type of the whole expression, for a library function taken as
    /// a value.
    pub(crate) ty: TypeId,
    /// `Type.name(...)`, a static member that is not a method, called: it
    /// is read as a member, and a library function gives the type of the
    /// call (`Machine::static_member`).
    pub(crate) called: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct NewInfo {
    /// The type written after `new`.
    pub(crate) ty: TypeId,
    pub(crate) constructor: Option<usize>,
    pub(crate) arguments: usize,
    /// The type of the last argument, for a `params` parameter.
    pub(crate) last_argument: Option<TypeId>,
    pub(crate) span: Span,
}

/// Everything a call needs that the checker already knows.
#[derive(Clone, Debug)]
pub(crate) struct CallInfo {
    pub(crate) target: CallTarget,
    pub(crate) arguments: usize,
    /// The type arguments the checker inferred for a generic function.
    pub(crate) type_arguments: Option<Vec<TypeId>>,
    /// The type of the last argument, for a `params` parameter.
    pub(crate) last_argument: Option<TypeId>,
    /// Where the call is written, for a stack trace: the name called.
    pub(crate) site: Span,
    /// The name called, for the library, which has no symbols.
    pub(crate) name: Box<str>,
    /// The type of the whole call, for the Lists and tuples the library
    /// makes.
    pub(crate) ty: TypeId,
    /// `defer`: the call waits in the frame until the function returns.
    pub(crate) deferred: bool,
}

/// What a call calls, and what the stack holds under the arguments.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CallTarget {
    /// A function, or a static method: nothing under the arguments.
    Function(SymbolId),
    /// `[receiver]`: a method, found on the receiver's class (virtual
    /// dispatch), or of the library when no class declares it.
    Method(SymbolId),
    /// `[this]`: `base.M(...)`, the base class's own method.
    BaseMethod(SymbolId),
    /// A static method of an interface reached through a type parameter,
    /// `T.Parse(...)`: the class's own, or the library's.
    StaticOf(Owner, SymbolId),
    /// `[callee]`: a function value.
    Value,
    /// `[receiver]` without an owner: a member of the library.
    Native(Option<Owner>),
    /// `[receiver]`: a field of an anonymous object, or the library.
    AnonymousOrNative,
    /// `base(...)` in a constructor of a class derived from `class`.
    Base {
        class: SymbolId,
        constructor: Option<usize>,
    },
}

impl CallTarget {
    /// How many values the stack holds under the arguments.
    pub(crate) fn operands(self) -> usize {
        match self {
            CallTarget::Function(_)
            | CallTarget::StaticOf(..)
            | CallTarget::Native(Some(_))
            | CallTarget::Base { .. } => 0,
            CallTarget::Method(_)
            | CallTarget::BaseMethod(_)
            | CallTarget::Value
            | CallTarget::Native(None)
            | CallTarget::AnonymousOrNative => 1,
        }
    }
}

/// Where a lambda finds a cell it captures, in the code that makes it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Capture {
    /// A slot of the enclosing unit, which holds the cell.
    Local(usize),
    /// A capture of the enclosing lambda.
    Capture(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Parameter {
    pub(crate) symbol: SymbolId,
    pub(crate) slot: usize,
    /// A lambda captures it: it lives in a cell.
    pub(crate) boxed: bool,
    /// Its declared type, when an argument may need converting to it or
    /// copying (a struct): `Compiler::stores`.
    pub(crate) store: Option<Option<TypeId>>,
}

/// The code of one function, method, constructor, accessor, lambda or
/// initial value.
#[derive(Clone, Debug)]
pub(crate) struct Unit {
    /// What it is, for a stack trace.
    pub(crate) code: Code,
    pub(crate) file: FileId,
    /// The class whose code it is, for `base(...)` and for the type
    /// arguments of `this`.
    pub(crate) class: Option<SymbolId>,
    /// The declared result, as the checker wrote it.
    pub(crate) result: Option<TypeId>,
    /// Can the value returned change when converted to the result type?
    pub(crate) coerces_result: bool,
    pub(crate) parameters: Vec<Parameter>,
    /// How many slots its variables need, parameters included.
    pub(crate) slots: usize,
    pub(crate) captures: Vec<Capture>,
    pub(crate) ops: Vec<Op>,
    /// One span per instruction: the expression being evaluated when it
    /// runs, where an exception without a place of its own points, and
    /// where a call is made from.
    pub(crate) spans: Vec<Span>,
    /// What a debugger needs and a release build leaves out: where each
    /// statement starts, the variables and their scopes (`DebugInfo`).
    pub(crate) debug: DebugInfo,
}

/// The statement that starts at an instruction: the places a debugger may
/// stop, and where a line breakpoint can go.
#[derive(Clone, Debug)]
pub(crate) struct StatementStart {
    pub(crate) pc: usize,
    pub(crate) span: Span,
}

/// A variable of a unit and where it is alive: from the instruction that
/// stored its first value up to the end of its block.
#[derive(Clone, Debug)]
pub(crate) struct LocalVariable {
    pub(crate) symbol: SymbolId,
    pub(crate) slot: usize,
    /// It lives in a cell, because a lambda captures it.
    pub(crate) boxed: bool,
    pub(crate) from: usize,
    pub(crate) to: usize,
}

/// The debug-only part of a `Unit`. Empty in a release build, so a
/// release file carries none of it (`compile_to_bytecode`).
#[derive(Clone, Debug, Default)]
pub(crate) struct DebugInfo {
    /// In order of `pc`.
    pub(crate) statements: Vec<StatementStart>,
    pub(crate) locals: Vec<LocalVariable>,
    /// The variables a lambda captures, parallel to `Unit::captures`.
    pub(crate) captured: Vec<SymbolId>,
}

/// A compiled program.
#[derive(Default)]
pub(crate) struct Compiled {
    pub(crate) units: Vec<Unit>,
    pub(crate) script: Option<usize>,
    pub(crate) functions: HashMap<SymbolId, usize>,
    /// By class, and the position of the constructor in the class.
    pub(crate) constructors: HashMap<(SymbolId, usize), usize>,
    /// The `get` and `set` of properties and indexers.
    pub(crate) getters: HashMap<SymbolId, usize>,
    pub(crate) setters: HashMap<SymbolId, usize>,
    /// Initial values: of fields, static fields, constants and enum values.
    pub(crate) values: HashMap<SymbolId, usize>,
    /// How many variables the script declares at its top level.
    pub(crate) globals: usize,
    /// The variable of each global, by number (debug builds only).
    pub(crate) global_symbols: Vec<SymbolId>,
}
