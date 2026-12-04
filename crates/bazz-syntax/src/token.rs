//! The tokens the lexer produces: `Token`, `TokenKind` and `Keyword`.
//!
//! Entry points: `Keyword::from_identifier` (the lexer calls it for every
//! word it reads), `Token` (the parser's input).
//! See spec/02-lexical-structure.md for the rules these types model.
//!
//! A token is the smallest piece of a program that means something: a name,
//! a number, a `{`. The lexer turns `var year = 2026` into four tokens, and the
//! parser never looks at characters again, only at tokens.

use crate::span::Span;

/// One token: what kind it is, and where it is in the source.
///
/// A token does not copy its text. `span.text(source)` gives it back when the
/// parser needs it, for example the digits of a number. This keeps a token
/// small (a kind and two offsets) and the token list cheap to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    /// A name you chose: `year`, `Circle`, `Divide`.
    Identifier,
    Keyword(Keyword),
    /// `2026`, `0xFF`, `0b1010` or `1_000_000`. The span keeps the prefix
    /// and the underscores; the value is read from the text when needed.
    /// `9223372036854775808` is lexed like any other integer: whether it
    /// fits (only right after a unary minus) is checked once the minus is
    /// known, in the parser.
    Integer,
    /// `3.14`. A dot must have a digit on both sides, so `0..3` stays a range.
    Float,
    /// `'a'` or `'\n'`: one character. The span keeps the quotes and any
    /// escape as written; the parser decodes it.
    Char,

    // Strings. A string is not one token but a small sequence, so the parser
    // sees the expressions inside `{...}` as ordinary tokens with their own
    // spans. `"Hi {name}!"` becomes:
    //
    //   StringStart  StringText("Hi ")  InterpolationStart  Identifier(name)
    //   InterpolationEnd  StringText("!")  StringEnd
    //
    // Why not one String token, lexed again later?
    // Because then every error inside an interpolation would need its
    // position patched back into the outer file. With separate tokens the
    // spans are right from the start. This is a compiler choice, not a
    // language rule, so it lives here and not in the spec.
    /// The opening `"`.
    StringStart,
    /// A run of literal text between the quotes. Escapes such as `\n` are
    /// still in the span as written; the parser decodes them.
    StringText,
    /// The `{` that starts an interpolation inside a string.
    InterpolationStart,
    /// The `}` that ends an interpolation and returns to the string.
    InterpolationEnd,
    /// The closing `"`.
    StringEnd,

    // Brackets.
    LeftParen,
    RightParen,
    LeftBracket,
    RightBracket,
    LeftBrace,
    RightBrace,

    // Punctuation.
    Comma,
    Dot,
    /// `..`, the half-open range in `0..3`.
    DotDot,
    Colon,
    /// `;`. You rarely type it: the lexer inserts one at the end of a line
    /// that can end a statement. `automatic` remembers which ones it made up,
    /// so an error can say "end of line" instead of "';'".
    Semicolon {
        automatic: bool,
    },
    /// `=>`, between the parameters and the body of a lambda.
    Arrow,
    /// `?`, after a type: `String?` is a String that may be null.
    Question,

    // Operators.
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Bang,
    Equal,
    EqualEqual,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    AndAnd,
    OrOr,
    PlusEqual,
    MinusEqual,
    StarEqual,
    SlashEqual,

    /// Always the last token. Its span is empty and sits at the end of the
    /// file, so "expected '}' but found end of file" can point there.
    EndOfFile,
}

/// A run of `///` lines: the documentation of the declaration after it
/// (spec chapter 2, "Doc comments").
///
/// It is not a token. The parser never sees it in the token list, where it
/// would have to be skipped at every turn; the lexer hands the doc comments
/// over in a list of their own, and the parser attaches each one to the
/// declaration that starts right after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocComment {
    /// From the first `///` to the end of the last line.
    pub span: Span,
    /// The text of each line, without the `///` and one space after it.
    pub lines: Vec<String>,
}

/// The reserved words of Bazz. You cannot use them as names.
///
/// `as`, `where`, `dynamic`, `params`, `get` and `set` are not here on
/// purpose: they only mean something in one place (`import A.B as C`,
/// `where T : IComparable<T>`, `new dynamic {}`, a `params` parameter, the
/// accessors of a property), so they stay usable as names everywhere else.
/// These are called contextual keywords.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Abstract,
    Base,
    Break,
    Catch,
    Class,
    Const,
    Continue,
    Defer,
    Else,
    Enum,
    False,
    Finally,
    For,
    Function,
    If,
    Import,
    In,
    Interface,
    Internal,
    Namespace,
    New,
    Null,
    Override,
    Private,
    Protected,
    Public,
    Readonly,
    Return,
    Static,
    Struct,
    Switch,
    This,
    Throw,
    Throws,
    True,
    Try,
    Typeof,
    Var,
    While,
}

impl Keyword {
    /// Every keyword with its spelling. One table, used in both directions,
    /// so the two can never disagree.
    const ALL: [(Keyword, &'static str); 39] = [
        (Keyword::Abstract, "abstract"),
        (Keyword::Base, "base"),
        (Keyword::Break, "break"),
        (Keyword::Catch, "catch"),
        (Keyword::Class, "class"),
        (Keyword::Const, "const"),
        (Keyword::Continue, "continue"),
        (Keyword::Defer, "defer"),
        (Keyword::Else, "else"),
        (Keyword::Enum, "enum"),
        (Keyword::False, "false"),
        (Keyword::Finally, "finally"),
        (Keyword::For, "for"),
        (Keyword::Function, "function"),
        (Keyword::If, "if"),
        (Keyword::Import, "import"),
        (Keyword::In, "in"),
        (Keyword::Interface, "interface"),
        (Keyword::Internal, "internal"),
        (Keyword::Namespace, "namespace"),
        (Keyword::New, "new"),
        (Keyword::Null, "null"),
        (Keyword::Override, "override"),
        (Keyword::Private, "private"),
        (Keyword::Protected, "protected"),
        (Keyword::Public, "public"),
        (Keyword::Readonly, "readonly"),
        (Keyword::Return, "return"),
        (Keyword::Static, "static"),
        (Keyword::Struct, "struct"),
        (Keyword::Switch, "switch"),
        (Keyword::This, "this"),
        (Keyword::Throw, "throw"),
        (Keyword::Throws, "throws"),
        (Keyword::True, "true"),
        (Keyword::Try, "try"),
        (Keyword::Typeof, "typeof"),
        (Keyword::Var, "var"),
        (Keyword::While, "while"),
    ];

    /// The keyword spelled `word`, or `None` if `word` is an ordinary name.
    ///
    /// The lexer reads a whole word first and asks afterwards. That is why
    /// `variable` is a name and not the keyword `var` followed by `iable`.
    pub fn from_identifier(word: &str) -> Option<Keyword> {
        Keyword::ALL
            .iter()
            .find(|(_, spelling)| *spelling == word)
            .map(|(keyword, _)| *keyword)
    }

    /// Every keyword's spelling, for an editor's completion list.
    pub fn spellings() -> impl Iterator<Item = &'static str> {
        Keyword::ALL.iter().map(|(_, spelling)| *spelling)
    }

    pub fn as_str(self) -> &'static str {
        Keyword::ALL
            .iter()
            .find(|(keyword, _)| *keyword == self)
            .map(|(_, spelling)| *spelling)
            .expect("every keyword is in Keyword::ALL")
    }
}

#[cfg(test)]
mod tests;
