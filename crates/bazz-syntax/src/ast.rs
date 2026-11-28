//! The syntax tree: the types the parser builds and the checker reads.
//!
//! Entry point: `File`, the tree of one `.bazz` file, returned by
//! `parser::parse`. `dump::file` prints a tree as compact text, which the
//! tests use. docs/03-parser.md explains how the tree is built.
//!
//! An AST (abstract syntax tree) is the program as nested data: a `Function`
//! holds a `Block`, which holds `Statement`s, which hold `Expression`s. It is
//! *abstract* because it keeps the meaning and drops what only helped you
//! write the code: commas, semicolons and comments are gone. Parentheses stay
//! as a `Parenthesized` node, so a diagnostic can underline them.
//!
//! Three choices shape every type in this file:
//!
//! - **Plain data.** Owned `Vec`s and `Box`es, no lifetimes and no methods
//!   with logic. Any stage can build, copy or compare a tree.
//! - **Every node has a span**, so every later error can point at the code.
//!   A node with many variants is a struct of `kind` plus `span`
//!   (`Expression`, `Statement`, `Type`), so the span is never forgotten.
//! - **Names are spans, not strings.** `name.text(source)` gives the text
//!   back, the same choice tokens make. It keeps the tree small and every
//!   name already carries its position. The one exception is the text of a
//!   string literal (`StringPart::Text`): escapes such as `\n` make it
//!   differ from the source, so it is decoded once, here, into a `String`.

pub mod dump;

use crate::span::Span;

/// One `.bazz` file.
#[derive(Clone, Debug, PartialEq)]
pub struct File {
    /// `namespace Bazzulto.Shapes`. `main.bazz` usually has none.
    pub namespace: Option<Path>,
    /// Declarations, imports and statements, in source order. The order
    /// matters in `main.bazz`, whose statements run from top to bottom.
    pub items: Vec<Item>,
    pub span: Span,
}

/// Something at the top level of a file.
///
/// Top-level `const` and `import` are statements (`StatementKind::Const` and
/// `StatementKind::Import`), because both may also appear inside a block.
/// Whether a file may hold statements at all (only `main.bazz` may) is a
/// question for the checker: the parser does not know the file's name.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Function(Function),
    Class(Class),
    Interface(Interface),
    Statement(Statement),
}

/// A dotted name: `Bazzulto.Shapes`, `Net.Stream`, or just `Circle`.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// One span per name between the dots.
    pub segments: Vec<Span>,
    pub span: Span,
}

/// `private`, `protected`, `internal` or `public`. A declaration without one
/// has `None`: what that means depends on where it is (spec chapter 11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visibility {
    pub kind: VisibilityKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VisibilityKind {
    Private,
    Protected,
    Internal,
    Public,
}

// ----- Declarations -----

/// A function, a method or an interface method signature.
///
/// One type serves all three, because they are written the same way. What
/// differs is the body: a function and a method have one, an abstract method
/// and an interface method do not (`body` is `None`).
#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub visibility: Option<Visibility>,
    pub is_static: bool,
    pub is_abstract: bool,
    pub is_override: bool,
    pub name: Span,
    /// The `T` and `U` of `function Pair<T, U>(...)`.
    pub type_parameters: Vec<Span>,
    pub parameters: Vec<Parameter>,
    /// What comes after the parameters, Go style: `None` for nothing, a type
    /// for one value, and a `TypeKind::Tuple` for several, as in
    /// `(Int, Error)`. Several results are a tuple type (spec chapter 9).
    pub result: Option<Type>,
    /// `where T : Comparable<T>`, one entry per `where`.
    pub constraints: Vec<Constraint>,
    pub body: Option<Block>,
    pub span: Span,
}

/// A parameter of a function or a lambda: `x: Int`, or just `x` in a lambda.
///
/// Function parameters always have a type (the parser insists); lambda
/// parameters may leave it to inference, so `ty` is an `Option`.
#[derive(Clone, Debug, PartialEq)]
pub struct Parameter {
    /// The span of the word `params`, on the last parameter of a function
    /// that collects its remaining arguments into a List:
    /// `function Sum(params xs: List<Int>)`.
    pub params: Option<Span>,
    pub name: Span,
    pub ty: Option<Type>,
    pub span: Span,
}

/// `where T : HasArea, Describable`: the interfaces one type parameter must
/// implement.
#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub parameter: Span,
    pub interfaces: Vec<Type>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub visibility: Option<Visibility>,
    pub is_abstract: bool,
    pub name: Span,
    pub type_parameters: Vec<Span>,
    /// Everything after the `:`. The parser cannot tell the base class from
    /// an interface (both are names), so it keeps them in order; the checker
    /// knows that only the first one may be a class.
    pub bases: Vec<Type>,
    /// `where T : Comparable<T>`, one entry per `where`, as on a function.
    pub constraints: Vec<Constraint>,
    pub members: Vec<Member>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Member {
    Field(Field),
    Method(Function),
    Constructor(Constructor),
    Const(Const),
}

/// `public static readonly DEFAULT_PATH: String = Home() + "/.config"`.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub visibility: Option<Visibility>,
    pub is_static: bool,
    pub is_readonly: bool,
    pub name: Span,
    pub ty: Type,
    pub value: Option<Expression>,
    pub span: Span,
}

/// `new(path: String) Error { ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Constructor {
    pub visibility: Option<Visibility>,
    pub parameters: Vec<Parameter>,
    /// `Some` for a constructor that can fail. The spec allows only `Error`
    /// here; the parser keeps whatever type was written and the checker
    /// says so if it is not `Error`.
    pub result: Option<Type>,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Interface {
    pub visibility: Option<Visibility>,
    pub name: Span,
    pub type_parameters: Vec<Span>,
    /// The interfaces this one extends: `interface Shape : Describable`.
    pub bases: Vec<Type>,
    /// `where T : Comparable<T>`, one entry per `where`, as on a class.
    pub constraints: Vec<Constraint>,
    /// Signatures only: every `body` is `None`. A method without a
    /// visibility is public (spec chapter 6).
    pub methods: Vec<Function>,
    pub span: Span,
}

/// `const MAX = 3` or `const MAX: Int = 3`, at the top level, in a class
/// or in a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Const {
    /// Only a top-level or class constant can have one.
    pub visibility: Option<Visibility>,
    pub name: Span,
    /// The type, when it is written; otherwise it comes from the value.
    pub ty: Option<Type>,
    pub value: Expression,
    pub span: Span,
}

/// `import Bazzulto.Shapes`, with its three forms in `kind`.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub path: Path,
    pub kind: ImportKind,
    pub span: Span,
}

/// The parser cannot tell `import A.B` (a namespace) from `import A.B.X` (one
/// name), because both are dotted names. The checker decides which it is.
#[derive(Clone, Debug, PartialEq)]
pub enum ImportKind {
    /// `import A.B`
    Whole,
    /// `import A.B as N`: the span of `N`.
    Alias(Span),
    /// `import A.B.{X, Y}`: the spans of `X` and `Y`.
    Selective(Vec<Span>),
}

// ----- Statements -----

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind {
    /// `var x`, `var x: Int = 1`, or `var q, err = Divide(10, 2)`.
    /// Destructuring (several names) always has a value and never a type.
    /// `_` is an ordinary name here; the checker treats it as a discard.
    Var {
        names: Vec<Span>,
        ty: Option<Type>,
        value: Option<Expression>,
    },
    Const(Const),
    /// `total += p`. The target is a name, a member, an index such as
    /// `xs[i]`, or `_`.
    Assign {
        target: Expression,
        operator: AssignOperator,
        value: Expression,
    },
    Expression(Expression),
    If {
        condition: Expression,
        then_block: Block,
        /// The `else`: a `Block`, or another `If` for `else if`.
        else_branch: Option<Box<Statement>>,
    },
    While {
        condition: Expression,
        body: Block,
    },
    /// `for x in xs`, or `for i, x in xs` with the position in `index`.
    For {
        index: Option<Span>,
        variable: Span,
        iterable: Expression,
        body: Block,
    },
    /// `return`, `return x` or `return 0, new Error("...")`.
    Return(Vec<Expression>),
    Break,
    Continue,
    /// `defer source.Close()`. The parser makes sure it is a call.
    Defer(Expression),
    Block(Block),
    Import(Import),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOperator {
    /// `=`
    Assign,
    /// `+=`
    Add,
    /// `-=`
    Subtract,
    /// `*=`
    Multiply,
    /// `/=`
    Divide,
}

/// `{ ... }`: a list of statements with its own scope.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub span: Span,
}

// ----- Expressions -----

#[derive(Clone, Debug, PartialEq)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionKind {
    /// The value is already read from the text, so `0xFF` is 255. A literal
    /// too large for an Int is reported (E0008) and stored as 0.
    Integer(i64),
    Float(f64),
    Bool(bool),
    Null,
    /// `"Hello {name}!"`: text and interpolations, in order.
    String(Vec<StringPart>),
    /// A name: its text is `span.text(source)`.
    Name,
    This,
    /// `base`, always followed by a call (`base(label)`) or a member
    /// (`base.Describe`), which are the nodes around it.
    Base,
    Unary {
        operator: UnaryOperator,
        operand: Box<Expression>,
    },
    Binary {
        operator: BinaryOperator,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    /// `f(a, b)`, `list.Map(f)`, or `Swap<String>(pair)` with type arguments.
    Call {
        callee: Box<Expression>,
        type_arguments: Vec<Type>,
        arguments: Vec<Expression>,
    },
    /// `object.name`
    Member {
        object: Box<Expression>,
        name: Span,
    },
    /// `list[index]`
    Index {
        object: Box<Expression>,
        index: Box<Expression>,
    },
    /// `x => x * 2`, `(a, b) => a + b`, `(a: Int) Int => { return a }`.
    Lambda {
        parameters: Vec<Parameter>,
        /// The return type, when it is written after the parameters.
        result: Option<Type>,
        body: LambdaBody,
    },
    /// `[1, 2, 3]`
    List(Vec<Expression>),
    /// `(ana.name, 31)`: always two or more elements.
    Tuple(Vec<Expression>),
    /// `new Box<Int>(42)`
    New {
        ty: Type,
        arguments: Vec<Expression>,
    },
    /// `new { name = "Ana", age = 30 }`
    AnonymousObject(Vec<ObjectField>),
    /// `new dynamic { ... }`. Parsed so the checker can report E0017: it is
    /// on the roadmap, not in the language yet.
    DynamicObject(Vec<ObjectField>),
    /// `(a + b)`. Kept so a diagnostic can underline the parentheses too.
    Parenthesized(Box<Expression>),
    /// Stands in for an expression that could not be parsed. The parser has
    /// already reported why, so later stages skip it silently.
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StringPart {
    /// Literal text with its escapes decoded: `\n` is a real newline here.
    Text { value: String, span: Span },
    /// The expression inside `{...}`.
    Interpolation(Expression),
}

#[derive(Clone, Debug, PartialEq)]
pub enum LambdaBody {
    Expression(Box<Expression>),
    Block(Block),
}

/// `name = "Ana"` inside `new { ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectField {
    pub name: Span,
    pub value: Expression,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOperator {
    /// `-x`
    Negate,
    /// `!x`
    Not,
    /// `typeof x`
    Typeof,
}

/// The binary operators, from the loosest to the tightest binding, as in the
/// table of spec chapter 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOperator {
    Or,
    And,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    Range,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

impl BinaryOperator {
    /// The operator as you write it, for messages and for `dump`.
    pub fn as_str(self) -> &'static str {
        match self {
            BinaryOperator::Or => "||",
            BinaryOperator::And => "&&",
            BinaryOperator::Equal => "==",
            BinaryOperator::NotEqual => "!=",
            BinaryOperator::Less => "<",
            BinaryOperator::LessEqual => "<=",
            BinaryOperator::Greater => ">",
            BinaryOperator::GreaterEqual => ">=",
            BinaryOperator::Range => "..",
            BinaryOperator::Add => "+",
            BinaryOperator::Subtract => "-",
            BinaryOperator::Multiply => "*",
            BinaryOperator::Divide => "/",
            BinaryOperator::Remainder => "%",
        }
    }
}

// ----- Types -----

/// A type as written in the source: `Int`, `List<Shape>`, `String?`.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    /// `Int`, `Bazzulto.Shapes.Circle`, `List<Int>`, `Comparable<T>`.
    /// `List` is not special to the parser: it is a name with an argument.
    Named { path: Path, arguments: Vec<Type> },
    /// `String?`
    Nullable(Box<Type>),
    /// `(String, Int)`: always two or more elements.
    Tuple(Vec<Type>),
    /// `(Int, Int) => Int`
    Function {
        parameters: Vec<Type>,
        result: Box<Type>,
    },
    /// Stands in for a type that could not be parsed (already reported).
    Error,
}
