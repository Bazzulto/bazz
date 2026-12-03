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
    /// `namespace MyApp.Shapes`. `main.bazz` usually has none.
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
    /// A class, or a struct (`Class::is_struct`).
    Class(Class),
    Interface(Interface),
    Enum(Enum),
    Statement(Statement),
}

/// The documentation of a declaration, from the `///` lines right before
/// it (spec chapter 2, "Doc comments"), cut into its sections.
///
/// The text stays Markdown, as written: `bazz doc` will render it. Only
/// the sections are read here, because they say which parameter a line is
/// about, and that is a question of structure, not of formatting.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    /// The paragraphs before the first section.
    pub summary: String,
    /// `- Parameter name: text`, one per parameter, in order.
    pub parameters: Vec<DocParameter>,
    /// `- Returns: text`.
    pub returns: Option<String>,
    /// `- Throws IndexError: text`, one per exception, in order.
    pub throws: Vec<DocThrows>,
    /// The paragraph after `Remarks:`.
    pub remarks: Option<String>,
    /// The paragraph after `Example:`, usually a code block.
    pub example: Option<String>,
    /// `- Deprecated 1.2: use Yell instead`: the declaration is on its way
    /// out (spec chapter 19, "Deprecation").
    pub deprecated: Option<Deprecation>,
    pub span: Span,
}

/// The `- Deprecated` section of a doc comment. Every use of the
/// declaration gets warning W0013, with `text` as its help line.
#[derive(Clone, Debug, PartialEq)]
pub struct Deprecation {
    /// The version that deprecated it, such as `1.2`, when one is written.
    pub since: Option<String>,
    /// What to do instead, usually naming the replacement.
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DocParameter {
    pub name: String,
    pub text: String,
}

/// `- Throws FormatError: when the text is not a number`: an exception
/// the declaration can throw, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct DocThrows {
    /// The class of the exception, as written: `FormatError`.
    pub class: String,
    pub text: String,
}

/// A dotted name: `MyApp.Shapes`, `Net.Stream`, or just `Circle`.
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
    pub doc: Option<Doc>,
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
    /// `(Int, Int)`. Several results are a tuple type (spec chapter 4).
    pub result: Option<Type>,
    /// The word `throws` after the result: the function can throw an
    /// exception to its caller (spec chapter 10).
    pub throws: Option<Span>,
    /// `where T : IComparable<T>`, one entry per `where`.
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

/// `where T : IHasArea, IDescribable`: the interfaces one type parameter must
/// implement.
#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub parameter: Span,
    pub interfaces: Vec<Type>,
    pub span: Span,
}

/// A class, or a struct: both are written the same way, with the same
/// members. What a struct may not do (inherit, be inherited, be abstract)
/// is checked by the checker (spec chapter 6, "Structs").
#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub doc: Option<Doc>,
    pub visibility: Option<Visibility>,
    pub is_abstract: bool,
    /// `struct Point { ... }`: a value type.
    pub is_struct: bool,
    pub name: Span,
    pub type_parameters: Vec<Span>,
    /// Everything after the `:`. The parser cannot tell the base class from
    /// an interface (both are names), so it keeps them in order; the checker
    /// knows that only the first one may be a class.
    pub bases: Vec<Type>,
    /// `where T : IComparable<T>`, one entry per `where`, as on a function.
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
    Property(Property),
    Indexer(Indexer),
}

/// `public static readonly DEFAULT_PATH: String = Home() + "/.config"`.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub doc: Option<Doc>,
    pub visibility: Option<Visibility>,
    pub is_static: bool,
    pub is_readonly: bool,
    pub name: Span,
    pub ty: Type,
    pub value: Option<Expression>,
    pub span: Span,
}

/// `new(path: String) throws { ... }`. A constructor has no result: one
/// that can fail throws (spec chapter 6).
#[derive(Clone, Debug, PartialEq)]
pub struct Constructor {
    pub doc: Option<Doc>,
    pub visibility: Option<Visibility>,
    pub parameters: Vec<Parameter>,
    /// `new(path: String) throws { ... }`: the constructor can throw.
    pub throws: Option<Span>,
    pub body: Block,
    pub span: Span,
}

/// `public Area: Float { get { return w * h } }`: a member read like a
/// field, computed by code (spec chapter 6, "Properties").
#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub doc: Option<Doc>,
    pub visibility: Option<Visibility>,
    pub is_static: bool,
    pub name: Span,
    pub ty: Type,
    pub body: PropertyBody,
    pub span: Span,
}

/// `public this[index: Int]: T { get { ... } set { ... } }`: what `c[i]`
/// means on an object of the class (spec chapter 6, "Indexers").
#[derive(Clone, Debug, PartialEq)]
pub struct Indexer {
    pub doc: Option<Doc>,
    pub visibility: Option<Visibility>,
    /// The word `this`, which stands where a name would.
    pub keyword: Span,
    pub parameter: Parameter,
    pub ty: Type,
    pub body: PropertyBody,
    pub span: Span,
}

/// What computes a property or an indexer.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyBody {
    /// `{ get; private set; }` or `{ get { ... } set { ... } }`. Each one
    /// is `None` when it is not written.
    Accessors {
        get: Option<Accessor>,
        set: Option<Accessor>,
    },
    /// `=> items.Count`: a getter written as one expression.
    Expression(Expression),
}

/// `get`, `private set`, or `set { ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Accessor {
    pub visibility: Option<Visibility>,
    /// The word `get` or `set`.
    pub keyword: Span,
    /// `None` for an auto accessor, `get;`: the compiler stores the value.
    pub body: Option<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Interface {
    pub doc: Option<Doc>,
    pub visibility: Option<Visibility>,
    pub name: Span,
    pub type_parameters: Vec<Span>,
    /// The interfaces this one extends: `interface Shape : IDescribable`.
    pub bases: Vec<Type>,
    /// `where T : IComparable<T>`, one entry per `where`, as on a class.
    pub constraints: Vec<Constraint>,
    /// Signatures only: every `body` is `None`. A method without a
    /// visibility is public (spec chapter 6).
    pub methods: Vec<Function>,
    /// `Current: T { get; }`: properties, with auto accessors only.
    pub properties: Vec<Property>,
    pub span: Span,
}

/// `enum Color { Red, Green, Blue }`, with methods after the values (spec
/// chapter 6, "Enums").
#[derive(Clone, Debug, PartialEq)]
pub struct Enum {
    pub doc: Option<Doc>,
    pub visibility: Option<Visibility>,
    /// `open enum FileMode`: a later version of the library may add
    /// values, so a `switch` over it needs a `_` arm (spec chapter 13).
    /// Only a library declaration file can say it (`parse_library`).
    pub is_open: bool,
    pub name: Span,
    pub values: Vec<EnumValue>,
    pub methods: Vec<Function>,
    pub span: Span,
}

/// `Red`, or `Open = 1` with an explicit Int value.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumValue {
    pub doc: Option<Doc>,
    pub name: Span,
    pub value: Option<Expression>,
    pub span: Span,
}

/// `const MAX = 3` or `const MAX: Int = 3`, at the top level, in a class
/// or in a block.
#[derive(Clone, Debug, PartialEq)]
pub struct Const {
    pub doc: Option<Doc>,
    /// Only a top-level or class constant can have one.
    pub visibility: Option<Visibility>,
    pub name: Span,
    /// The type, when it is written; otherwise it comes from the value.
    pub ty: Option<Type>,
    pub value: Expression,
    pub span: Span,
}

/// `import MyApp.Shapes`, with its three forms in `kind`.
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
    /// `var x`, `var x: Int = 1`, or `var q, err = try Divide(10, 2)`.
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
    /// `throw new Error("...")`, or `throw` alone, which throws again the
    /// exception a `catch` caught (spec chapter 10).
    Throw(Option<Expression>),
    /// `try { ... } catch (e: IndexError) { ... } finally { ... }`. The
    /// parser makes sure there is at least one `catch` or a `finally`.
    Try {
        body: Block,
        catches: Vec<Catch>,
        finally: Option<Block>,
    },
    Block(Block),
    Import(Import),
}

/// `catch (e: IndexError) { ... }`: the type of exception it catches, and
/// the name its block sees it by (`_` for none).
#[derive(Clone, Debug, PartialEq)]
pub struct Catch {
    pub name: Span,
    pub ty: Type,
    pub body: Block,
    pub span: Span,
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
    /// The value is already read from the text, so `0xFF` is 255. It is an
    /// `i128` because a literal may be a UInt64 above the largest Int,
    /// where the checker sees that a UInt64 is expected (spec chapter 3);
    /// one above the largest Int anywhere else is E0008, reported by the
    /// checker. A literal too large for any integer type is reported by
    /// the parser (E0008) and stored as 0.
    Integer(i128),
    Float(f64),
    /// `'a'`, with its escape decoded.
    Char(char),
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
        /// The word `throws`, before the `=>`: `(path: String) String
        /// throws => Read(path)`.
        throws: Option<Span>,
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
    /// `new Point { x = 1, y = 2 }`: an object initializer.
    Initializer {
        ty: Type,
        fields: Vec<ObjectField>,
    },
    /// `new { name = "Ana", age = 30 }`
    AnonymousObject(Vec<ObjectField>),
    /// `new dynamic { ... }`. Parsed so the checker can report E0017: it is
    /// on the roadmap, not in the language yet.
    DynamicObject(Vec<ObjectField>),
    /// `(a + b)`. Kept so a diagnostic can underline the parentheses too.
    Parenthesized(Box<Expression>),
    /// `List<Int>` in `typeof(List<Int>)`: a type where only a type can be
    /// written (spec chapter 8).
    TypeName(Type),
    /// `try a / b`: the value of the expression, or the exception it
    /// threw, as a result `(T, Error)` (spec chapter 9). It reaches as far
    /// right as an expression goes, so `try a / b` is `try (a / b)`.
    Try(Box<Expression>),
    /// `shape is Circle c`: does the value match the pattern? A Bool. A
    /// binding in the pattern is a new variable (spec chapter 5, "Type
    /// patterns").
    Is {
        value: Box<Expression>,
        pattern: Box<Pattern>,
    },
    /// `color switch { Color.Red => "r", _ => "?" }`.
    Switch {
        subject: Box<Expression>,
        arms: Vec<SwitchArm>,
    },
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

/// `Color.Red => "red"`: one arm of a `switch` expression, with its
/// guard when it has one: `Circle c when c.Radius > 1 => "big"`.
#[derive(Clone, Debug, PartialEq)]
pub struct SwitchArm {
    pub pattern: Pattern,
    pub guard: Option<Expression>,
    pub value: Expression,
    pub span: Span,
}

/// What an arm of a `switch` matches (spec chapter 5, "switch").
#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    /// `_`: anything.
    Discard(Span),
    /// A constant or an enum value: `3`, `"yes"`, `MAX`, `Color.Red`. The
    /// parser reads only names, dots and literals here; whether the value
    /// is a constant is the checker's question.
    ///
    /// A bare name that names a type, `Circle`, is read here too: the
    /// parser cannot tell `Circle` from the constant `MAX`. Phase B looks
    /// the name up and, when it is a type, records the type under the
    /// span of the expression (`Program::pattern_type`).
    Value(Expression),
    /// A type the parser knows is one, because it has type arguments, a
    /// `?` or a binding after it: `List<Int>`, `Circle?`, `Circle c`. The
    /// binding is the name of the new variable.
    Type { ty: Type, binding: Option<Span> },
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
    /// `Int`, `MyApp.Shapes.Circle`, `List<Int>`, `IComparable<T>`.
    /// `List` is not special to the parser: it is a name with an argument.
    Named { path: Path, arguments: Vec<Type> },
    /// `String?`
    Nullable(Box<Type>),
    /// `(String, Int)`: always two or more elements.
    Tuple(Vec<Type>),
    /// `(Int, Int) => Int`, or `(String) throws => String` for a function
    /// that can throw.
    Function {
        parameters: Vec<Type>,
        result: Box<Type>,
        throws: bool,
    },
    /// Stands in for a type that could not be parsed (already reported).
    Error,
}
