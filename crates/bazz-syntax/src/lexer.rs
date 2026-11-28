//! The lexer: from source text to tokens.
//!
//! Entry point: `lex`, which the parser (and the tests) call with the text of
//! one file. Read docs/02-lexer.md first: it explains the ideas this file
//! implements, with diagrams. The rules come from spec/02-lexical-structure.md.
//!
//! # How the lexer is organized
//!
//! The lexer walks the source once, from the first byte to the last. At each
//! step it looks at the current character and decides which kind of token
//! starts there. The work is split in three parts:
//!
//! 1. `Lexer::code_token` reads ordinary code: names, numbers, operators.
//! 2. `Lexer::string_part` reads the inside of a string, and hands control
//!    back to `code_token` for each `{...}` interpolation.
//! 3. `insert_automatic_semicolons` runs at the very end, over the finished
//!    token list, and adds the `;` you did not type.
//!
//! Parts 1 and 2 take turns through a stack of *modes* (see `Mode`): the top
//! of the stack says whether the next character belongs to code or to string
//! text.

use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::{Keyword, Token, TokenKind};

/// Turns the text of one file into tokens.
///
/// It always returns a full token list ending in `EndOfFile`, even when the
/// text has mistakes. Each mistake becomes a diagnostic, and the lexer keeps
/// going after it. That is called *error recovery*: one typo at the top of a
/// file should not hide the mistakes below it.
pub fn lex(source: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut lexer = Lexer::new(source);
    lexer.run();
    let tokens = insert_automatic_semicolons(&lexer.tokens, &lexer.newline_before);
    (tokens, lexer.diagnostics)
}

/// What the lexer is reading right now.
///
/// Most of the time it reads code. A `"` switches it to string text, and a
/// `{` inside that string switches it back to code until the matching `}`.
/// Because a string can sit inside an interpolation, which sits inside a
/// string, and so on, the modes form a stack:
///
/// ```text
/// Console.WriteLine("a {f("b {x}")} c")
///  code              ^string ^code ^string ^code
/// ```
enum Mode {
    /// Ordinary code. `interpolation` is set when this code is the inside of
    /// a `{...}` in a string; at the bottom of the stack it is `None`.
    Code {
        interpolation: Option<Interpolation>,
    },
    /// The text of a string. `quote` is the byte offset of its opening `"`,
    /// so an unclosed string can be reported from where it starts.
    String { quote: usize },
}

/// What the lexer remembers about one `{...}` inside a string.
struct Interpolation {
    /// The span of the `{`, for error messages.
    open: Span,
    /// How many `{` of ordinary code are open inside the interpolation. In
    /// `"{new { a = 1 }.a}"` the `}` after `1` closes the object, not the
    /// interpolation: only a `}` at depth 0 ends it.
    depth: usize,
    /// The number of tokens before the `{`. If it has not grown when the
    /// closing `}` arrives, the interpolation was empty.
    first_token: usize,
}

struct Lexer<'source> {
    source: &'source str,
    /// The byte offset of the next character to read.
    position: usize,
    tokens: Vec<Token>,
    /// One entry per token: was there a line break between this token and
    /// the one before it? `insert_automatic_semicolons` needs exactly this.
    newline_before: Vec<bool>,
    /// A line break was skipped since the last token was emitted.
    saw_newline: bool,
    /// Never empty: the bottom entry is the file's own code.
    modes: Vec<Mode>,
    diagnostics: Vec<Diagnostic>,
}

impl<'source> Lexer<'source> {
    fn new(source: &'source str) -> Lexer<'source> {
        Lexer {
            source,
            position: 0,
            tokens: Vec::new(),
            newline_before: Vec::new(),
            saw_newline: false,
            modes: vec![Mode::Code {
                interpolation: None,
            }],
            diagnostics: Vec::new(),
        }
    }

    /// The main loop: read one token (or one piece of a string) at a time,
    /// in whatever mode is on top of the stack, until the file ends.
    fn run(&mut self) {
        loop {
            let in_string = matches!(self.modes.last(), Some(Mode::String { .. }));
            let finished = if in_string {
                self.string_part();
                false
            } else {
                !self.code_token()
            };
            if finished {
                break;
            }
        }
        // The end of the file counts as a line break, so the last line gets
        // its automatic `;` even when the file does not end with a newline.
        self.saw_newline = true;
        let end = self.source.len();
        self.emit(TokenKind::EndOfFile, end);
    }

    // ----- Reading characters -----
    //
    // The source is UTF-8, so one character can be one to four bytes. These
    // helpers hide that: they look at and step over whole characters, and
    // `position` always lands on the first byte of one.

    fn peek(&self) -> Option<char> {
        self.source[self.position..].chars().next()
    }

    /// The character `ahead` places after the current one (0 is the current).
    fn peek_at(&self, ahead: usize) -> Option<char> {
        self.source[self.position..].chars().nth(ahead)
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek()?;
        self.position += character.len_utf8();
        Some(character)
    }

    /// Steps over characters while `keep` says they belong to the token.
    fn bump_while(&mut self, keep: impl Fn(char) -> bool) {
        while self.peek().is_some_and(&keep) {
            self.bump();
        }
    }

    /// Adds a token that runs from `start` to the current position.
    fn emit(&mut self, kind: TokenKind, start: usize) {
        self.tokens.push(Token {
            kind,
            span: Span::new(start, self.position),
        });
        self.newline_before.push(self.saw_newline);
        self.saw_newline = false;
    }

    fn report(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// The interpolation the lexer is inside of, if the top mode is the code
    /// of a `{...}`.
    fn current_interpolation(&mut self) -> Option<&mut Interpolation> {
        match self.modes.last_mut() {
            Some(Mode::Code { interpolation }) => interpolation.as_mut(),
            _ => None,
        }
    }

    // ----- Code -----

    /// Reads the next token of ordinary code. Returns `false` at the end of
    /// the file, which ends the main loop.
    fn code_token(&mut self) -> bool {
        self.skip_space_and_comments();
        let start = self.position;
        let inside_interpolation = self.current_interpolation().is_some();

        let Some(character) = self.peek() else {
            if inside_interpolation {
                self.unclosed_interpolation();
                return true;
            }
            return false;
        };

        match character {
            // `skip_space_and_comments` stops at a line break only inside an
            // interpolation, where a line break is a mistake.
            '\n' => self.unclosed_interpolation(),
            'a'..='z' | 'A'..='Z' | '_' => self.name(),
            '0'..='9' => self.number(),
            // A letter outside ASCII, such as the `ñ` of `ñandu`, starts a
            // name too. `name` reads the whole word and reports E0006, which
            // explains the problem better than "unexpected character".
            other if other.is_alphabetic() => self.name(),
            '"' => {
                self.bump();
                self.emit(TokenKind::StringStart, start);
                self.modes.push(Mode::String { quote: start });
            }
            '{' => {
                self.bump();
                if let Some(interpolation) = self.current_interpolation() {
                    interpolation.depth += 1;
                }
                self.emit(TokenKind::LeftBrace, start);
            }
            '}' => self.right_brace(),
            _ => self.operator(character),
        }
        true
    }

    /// Skips spaces, line breaks and comments, remembering whether a line
    /// break went by. Inside an interpolation it stops before a line break,
    /// so `code_token` can report it.
    fn skip_space_and_comments(&mut self) {
        let inside_interpolation = self.current_interpolation().is_some();
        loop {
            match (self.peek(), self.peek_at(1)) {
                (Some(' ' | '\t' | '\r'), _) => {
                    self.bump();
                }
                (Some('\n'), _) if !inside_interpolation => {
                    self.bump();
                    self.saw_newline = true;
                }
                // A line comment runs to the end of the line. The line break
                // itself is left for the next turn of the loop, so it still
                // counts for automatic semicolons.
                (Some('/'), Some('/')) => self.bump_while(|character| character != '\n'),
                (Some('/'), Some('*')) => self.block_comment(),
                _ => return,
            }
        }
    }

    /// Skips a `/* ... */` comment. They do not nest: the first `*/` ends it.
    fn block_comment(&mut self) {
        let start = self.position;
        self.bump();
        self.bump();
        loop {
            match (self.peek(), self.peek_at(1)) {
                (Some('*'), Some('/')) => {
                    self.bump();
                    self.bump();
                    return;
                }
                (Some(character), _) => {
                    // A comment that spans lines counts as a line break, as
                    // the spec says, so `a /* ... */ b` on two lines still
                    // gets its automatic `;`.
                    if character == '\n' {
                        self.saw_newline = true;
                    }
                    self.bump();
                }
                (None, _) => {
                    self.report(
                        Diagnostic::error(
                            "E0004",
                            "this comment is never closed",
                            Span::new(start, start + 2),
                            "the comment starts here",
                        )
                        .with_help("add `*/` where the comment should end"),
                    );
                    return;
                }
            }
        }
    }

    /// Reads a name, then decides whether it is a keyword.
    ///
    /// The whole word is read first, and only then looked up in the keyword
    /// table. That is why `iffy` is a name: the lexer never stops at `if`.
    fn name(&mut self) {
        let start = self.position;
        // Read every letter, digit or `_`, ASCII or not, so a word like
        // `año` stays one word and the error can name it whole.
        let mut first_non_ascii: Option<(usize, char)> = None;
        while let Some(character) = self.peek() {
            if character != '_' && !character.is_alphanumeric() {
                break;
            }
            if !character.is_ascii() && first_non_ascii.is_none() {
                first_non_ascii = Some((self.position, character));
            }
            self.bump();
        }
        let source = self.source;
        let word = &source[start..self.position];

        if let Some((at, letter)) = first_non_ascii {
            let mut diagnostic = Diagnostic::error(
                "E0006",
                format!("the name `{word}` contains `{letter}`, which is not an ASCII letter"),
                Span::new(at, at + letter.len_utf8()),
                "names use only A-Z, a-z, 0-9 and _",
            );
            diagnostic = match ascii_spelling(word) {
                Some(suggestion) => diagnostic.with_help(format!(
                    "spell it with ASCII letters, for example `{suggestion}`, or choose another name"
                )),
                None => diagnostic.with_help("spell it with ASCII letters, or choose another name"),
            };
            self.report(diagnostic);
            // Still a name: the parser can carry on as if it were spelled
            // right, and report the next real problem.
            self.emit(TokenKind::Identifier, start);
            return;
        }

        let kind = match Keyword::from_identifier(word) {
            Some(keyword) => TokenKind::Keyword(keyword),
            None => TokenKind::Identifier,
        };
        self.emit(kind, start);
    }

    /// Reads a number: `2026`, `0xFF`, `0b1010`, `1_000` or `3.14`.
    ///
    /// The lexer reads the whole run of letters, digits and `_` first, even
    /// letters that cannot belong to the number. So `0b102` is one token, and
    /// the error can point at the `2` inside it instead of reporting a number
    /// `0b10` followed by a mysterious number `2`.
    fn number(&mut self) {
        let start = self.position;
        self.bump_while(|character| character.is_ascii_alphanumeric() || character == '_');

        // A dot makes a float only when a digit follows it, and only after a
        // plain decimal number. So `0..3` stays a range and `1.Round(2)`
        // stays a method call on the integer `1`.
        let plain_decimal = self.source[start..self.position]
            .chars()
            .all(|character| character.is_ascii_digit() || character == '_');
        let digit_after_dot = self.peek() == Some('.')
            && self
                .peek_at(1)
                .is_some_and(|character| character.is_ascii_digit());

        if plain_decimal && digit_after_dot {
            self.bump();
            self.bump_while(|character| character.is_ascii_alphanumeric() || character == '_');
            self.emit(TokenKind::Float, start);
            self.check_float(start);
        } else {
            self.emit(TokenKind::Integer, start);
            self.check_integer(start);
        }
    }

    /// Reports a malformed integer (E0007). Whether it fits in an Int is not
    /// checked here: that is E0008, and only the parser knows whether a
    /// unary minus stands in front of it.
    fn check_integer(&mut self, start: usize) {
        let source = self.source;
        let text = &source[start..self.position];
        let (base, digits_start) = if text.starts_with("0x") {
            (Base::Hexadecimal, 2)
        } else if text.starts_with("0b") {
            (Base::Binary, 2)
        } else {
            (Base::Decimal, 0)
        };
        let digits = &text[digits_start..];

        if base != Base::Decimal && !digits.chars().any(|character| character != '_') {
            let diagnostic = Diagnostic::error(
                "E0007",
                format!("the number `{text}` has no digits after its prefix"),
                Span::new(start, self.position),
                format!("a {} number needs at least one digit", base.name()),
            )
            .with_help(format!(
                "write the digits, for example `{}`",
                base.example()
            ));
            self.report(diagnostic);
            return;
        }

        for (offset, character) in digits.char_indices() {
            if character == '_' || base.allows(character) {
                continue;
            }
            let at = start + digits_start + offset;
            let diagnostic = Lexer::bad_digit(text, start, base, character, at);
            self.report(diagnostic);
            return;
        }

        self.check_trailing_underscore(text, start);
    }

    /// The diagnostic for a character that is not a digit of `base`.
    /// `text` starts at byte `start`, and the bad character sits at `at`.
    fn bad_digit(text: &str, start: usize, base: Base, character: char, at: usize) -> Diagnostic {
        let span = Span::new(at, at + character.len_utf8());

        // `0_x10`: underscores between the `0` and the `x` of a prefix. Read
        // as decimal, the `x` is the first bad digit, but the real mistake is
        // the `_`, so point there instead.
        let before = &text[..at - start];
        let splits_prefix = base == Base::Decimal
            && matches!(character, 'x' | 'b')
            && before.len() > 1
            && before.starts_with('0')
            && before[1..].chars().all(|underscore| underscore == '_');
        if splits_prefix {
            return Diagnostic::error(
                "E0007",
                format!("`_` splits the prefix of `{text}`"),
                Span::new(start + 1, start + 2),
                "`_` may not appear inside a prefix",
            )
            .with_help(format!(
                "write `0{character}` with nothing between the `0` and the `{character}`"
            ));
        }

        let help = match (base, character) {
            (Base::Decimal, 'X' | 'B') => format!(
                "write the prefix in lowercase: `0{}`",
                character.to_ascii_lowercase()
            ),
            (Base::Decimal, _) => {
                "a name cannot start with a digit; for hexadecimal, start with `0x`".to_string()
            }
            (_, _) => format!(
                "fix the digits, or write the number in decimal without `{}`",
                base.prefix()
            ),
        };
        Diagnostic::error(
            "E0007",
            format!("`{character}` is not a {} digit", base.name()),
            span,
            base.digit_rule(),
        )
        .with_help(help)
    }

    /// Reports a `_` at the end of a number, such as `1000_`.
    fn check_trailing_underscore(&mut self, text: &str, start: usize) {
        if text.ends_with('_') {
            let end = start + text.len();
            let diagnostic = Diagnostic::error(
                "E0007",
                format!("the number `{text}` ends with `_`"),
                Span::new(end - 1, end),
                "`_` may not end a number",
            )
            .with_help(format!("remove it: `{}`", text.trim_end_matches('_')));
            self.report(diagnostic);
        }
    }

    /// Reports a malformed float. Both sides of the dot are decimal digits,
    /// with `_` allowed between digits, as in `1_000.25`.
    fn check_float(&mut self, start: usize) {
        let source = self.source;
        let text = &source[start..self.position];
        let dot = text.find('.').expect("a float has a dot");
        let fraction = &text[dot + 1..];

        for (offset, character) in fraction.char_indices() {
            if character == '_' || character.is_ascii_digit() {
                continue;
            }
            let at = start + dot + 1 + offset;
            let diagnostic = Diagnostic::error(
                "E0007",
                format!("`{character}` is not a decimal digit"),
                Span::new(at, at + character.len_utf8()),
                Base::Decimal.digit_rule(),
            )
            .with_help("a float is written with decimal digits on both sides of the dot");
            self.report(diagnostic);
            return;
        }

        // `1_.5`: an underscore must sit between two digits, and the dot is
        // not a digit. (`1._5` never gets here: no digit follows the dot, so
        // it is the integer `1` and a member access `._5`.)
        if text[..dot].ends_with('_') {
            let at = start + dot - 1;
            let diagnostic = Diagnostic::error(
                "E0007",
                format!("`_` touches the dot in `{text}`"),
                Span::new(at, at + 1),
                "`_` may not sit next to the dot",
            )
            .with_help(format!("remove it: `{}`", text.replace("_.", ".")));
            self.report(diagnostic);
            return;
        }

        self.check_trailing_underscore(text, start);
    }

    /// Reads an operator or a punctuation mark.
    ///
    /// Several start with the same character (`=`, `==`, `=>`), so the lexer
    /// peeks one character ahead and always takes the longest one that fits.
    /// That rule is called *maximal munch*.
    fn operator(&mut self, character: char) {
        let start = self.position;
        let next = self.peek_at(1);
        self.bump();

        let kind = match character {
            '(' => TokenKind::LeftParen,
            ')' => TokenKind::RightParen,
            '[' => TokenKind::LeftBracket,
            ']' => TokenKind::RightBracket,
            ',' => TokenKind::Comma,
            ':' => TokenKind::Colon,
            ';' => TokenKind::Semicolon { automatic: false },
            '?' => TokenKind::Question,
            '.' => self.longest(next, '.', TokenKind::DotDot, TokenKind::Dot),
            '+' => self.longest(next, '=', TokenKind::PlusEqual, TokenKind::Plus),
            '-' => self.longest(next, '=', TokenKind::MinusEqual, TokenKind::Minus),
            '*' => self.longest(next, '=', TokenKind::StarEqual, TokenKind::Star),
            '/' => self.longest(next, '=', TokenKind::SlashEqual, TokenKind::Slash),
            '%' => TokenKind::Percent,
            '!' => self.longest(next, '=', TokenKind::BangEqual, TokenKind::Bang),
            '<' => self.longest(next, '=', TokenKind::LessEqual, TokenKind::Less),
            '>' => self.longest(next, '=', TokenKind::GreaterEqual, TokenKind::Greater),
            '=' => match next {
                Some('=') => {
                    self.bump();
                    TokenKind::EqualEqual
                }
                Some('>') => {
                    self.bump();
                    TokenKind::Arrow
                }
                _ => TokenKind::Equal,
            },
            '&' if next == Some('&') => {
                self.bump();
                TokenKind::AndAnd
            }
            '|' if next == Some('|') => {
                self.bump();
                TokenKind::OrOr
            }
            other => {
                self.unexpected_character(other, start);
                return;
            }
        };
        self.emit(kind, start);
    }

    /// Maximal munch for a pair such as `<` and `<=`: when the character
    /// after the first one is `second`, take it too and return `long`.
    fn longest(
        &mut self,
        next: Option<char>,
        second: char,
        long: TokenKind,
        short: TokenKind,
    ) -> TokenKind {
        if next == Some(second) {
            self.bump();
            long
        } else {
            short
        }
    }

    /// Reports a character that cannot start any token (E0001). The lexer
    /// has already stepped over it, so the next token starts right after.
    fn unexpected_character(&mut self, character: char, start: usize) {
        let help = match character {
            '&' => "Bazz writes \"and\" as `&&`".to_string(),
            '|' => "Bazz writes \"or\" as `||`".to_string(),
            '\'' => "strings use double quotes: \"...\"".to_string(),
            _ => "remove it, or put it inside a string or a comment".to_string(),
        };
        self.report(
            Diagnostic::error(
                "E0001",
                format!("`{}` cannot start a token", character.escape_debug()),
                Span::new(start, self.position),
                "unexpected character",
            )
            .with_help(help),
        );
    }

    /// Reads a `}`: it closes either a block of code or an interpolation.
    fn right_brace(&mut self) {
        let start = self.position;
        let tokens_so_far = self.tokens.len();
        self.bump();

        let Some(interpolation) = self.current_interpolation() else {
            self.emit(TokenKind::RightBrace, start);
            return;
        };
        if interpolation.depth > 0 {
            interpolation.depth -= 1;
            self.emit(TokenKind::RightBrace, start);
            return;
        }

        // A `}` at depth 0: the interpolation ends, back to the string.
        let open = interpolation.open;
        let empty = interpolation.first_token == tokens_so_far;
        if empty {
            self.report(
                Diagnostic::error(
                    "E0005",
                    "this interpolation is empty",
                    Span::new(open.start, self.position),
                    "nothing between the braces",
                )
                .with_help("put an expression inside, such as `{name}`, or write `\\{` for a literal brace"),
            );
        }
        self.emit(TokenKind::InterpolationEnd, start);
        self.modes.pop();
    }

    /// Reports an interpolation that reaches the end of its line (E0005),
    /// then closes it and its string, so the rest of the file is read as
    /// code again.
    fn unclosed_interpolation(&mut self) {
        let open = match self.current_interpolation() {
            Some(interpolation) => interpolation.open,
            None => return,
        };
        self.report(
            Diagnostic::error(
                "E0005",
                "this interpolation is not closed on its line",
                open,
                "the interpolation starts here",
            )
            .with_help("add the matching `}` before the end of the line"),
        );
        // Empty tokens stand in for the missing `}` and `"`. They keep the
        // token list well formed, so the parser does not report the same
        // mistake a second time.
        let here = self.position;
        self.emit(TokenKind::InterpolationEnd, here);
        self.modes.pop();
        self.emit(TokenKind::StringEnd, here);
        self.modes.pop();
    }

    // ----- Strings -----

    /// Reads the inside of a string up to its end, an escape it cannot
    /// accept, or the next `{`.
    ///
    /// Literal text becomes `StringText` tokens. Escapes such as `\n` stay
    /// inside the text as written: the parser turns them into characters.
    /// The lexer only checks that each escape is one Bazz knows.
    fn string_part(&mut self) {
        let text_start = self.position;
        loop {
            match self.peek() {
                None | Some('\n') => {
                    self.emit_text(text_start);
                    self.unclosed_string();
                    return;
                }
                Some('"') => {
                    self.emit_text(text_start);
                    let start = self.position;
                    self.bump();
                    self.emit(TokenKind::StringEnd, start);
                    self.modes.pop();
                    return;
                }
                Some('{') => {
                    self.emit_text(text_start);
                    let start = self.position;
                    self.bump();
                    let first_token = self.tokens.len() + 1;
                    self.emit(TokenKind::InterpolationStart, start);
                    self.modes.push(Mode::Code {
                        interpolation: Some(Interpolation {
                            open: Span::new(start, self.position),
                            depth: 0,
                            first_token,
                        }),
                    });
                    return;
                }
                // An escape stays part of the same run of text.
                Some('\\') => self.escape(),
                Some(_) => {
                    self.bump();
                }
            }
        }
    }

    /// Adds the literal text read since `start`, if there is any.
    fn emit_text(&mut self, start: usize) {
        if self.position > start {
            self.emit(TokenKind::StringText, start);
        }
    }

    /// Steps over a backslash escape, and reports it if Bazz does not know
    /// it (E0003). A backslash at the end of the line is left alone: the
    /// string is unclosed, and `string_part` reports that instead.
    fn escape(&mut self) {
        let start = self.position;
        self.bump();
        match self.peek() {
            None | Some('\n') => {}
            Some('n' | 't' | '"' | '\\' | '{' | '}') => {
                self.bump();
            }
            Some(other) => {
                self.bump();
                self.report(
                    Diagnostic::error(
                        "E0003",
                        format!("`\\{}` is not a valid escape", other.escape_debug()),
                        Span::new(start, self.position),
                        "unknown escape sequence",
                    )
                    .with_help(
                        "use one of \\n \\t \\\" \\\\ \\{ \\}; for a backslash itself, write `\\\\`",
                    ),
                );
            }
        }
    }

    /// Reports a string that reaches the end of its line (E0002), then ends
    /// it there so the next line is read as code again.
    fn unclosed_string(&mut self) {
        let Some(Mode::String { quote }) = self.modes.last() else {
            return;
        };
        let quote = *quote;
        self.report(
            Diagnostic::error(
                "E0002",
                "this string is not closed on its line",
                Span::new(quote, self.position),
                "the string starts here and runs to the end of the line",
            )
            .with_help(
                "add a closing `\"`; a string must end on the line it starts, use `\\n` for a line break",
            ),
        );
        let here = self.position;
        self.emit(TokenKind::StringEnd, here);
        self.modes.pop();
    }
}

/// The three ways to write an integer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Base {
    Decimal,
    Hexadecimal,
    Binary,
}

impl Base {
    fn allows(self, character: char) -> bool {
        match self {
            Base::Decimal => character.is_ascii_digit(),
            Base::Hexadecimal => character.is_ascii_hexdigit(),
            Base::Binary => matches!(character, '0' | '1'),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Base::Decimal => "decimal",
            Base::Hexadecimal => "hexadecimal",
            Base::Binary => "binary",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Base::Decimal => "",
            Base::Hexadecimal => "0x",
            Base::Binary => "0b",
        }
    }

    fn example(self) -> &'static str {
        match self {
            Base::Decimal => "2026",
            Base::Hexadecimal => "0xFF",
            Base::Binary => "0b1010",
        }
    }

    fn digit_rule(self) -> &'static str {
        match self {
            Base::Decimal => "decimal numbers use only 0-9",
            Base::Hexadecimal => "hexadecimal numbers use 0-9 and A-F",
            Base::Binary => "binary numbers use only 0 and 1",
        }
    }
}

/// An ASCII spelling of `word` for the E0006 help line: `año` becomes `ano`.
///
/// Only common accented Latin letters are folded. If any other character is
/// left, there is no good suggestion and the help line says so in general.
fn ascii_spelling(word: &str) -> Option<String> {
    let mut spelling = String::with_capacity(word.len());
    for character in word.chars() {
        let folded = match character {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
            'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' => 'A',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' => 'O',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'ñ' => 'n',
            'Ñ' => 'N',
            'ç' => 'c',
            'Ç' => 'C',
            ascii if ascii.is_ascii() => ascii,
            _ => return None,
        };
        spelling.push(folded);
    }
    Some(spelling)
}

/// Adds the `;` you did not type.
///
/// Bazz ends a statement at the end of its line. The parser, though, should
/// not have to think about lines: it only wants to see `;`. So after the
/// whole file is lexed, this pass turns the right line breaks into
/// `Semicolon { automatic: true }` tokens. The rules, from spec chapter 2:
///
/// 1. A line break gets a `;` when the token before it can end a statement
///    (`ends_statement`).
/// 2. Not when the next line continues the expression: it starts with `.`,
///    `)`, `]`, `else` or a binary operator (`continues_line`).
/// 3. Not inside `( )` or `[ ]`, where a line break is only layout. A `{ }`
///    inside them (the block body of a lambda) gets semicolons again.
///
/// `newline_before[i]` says whether a line break came before `tokens[i]`.
fn insert_automatic_semicolons(tokens: &[Token], newline_before: &[bool]) -> Vec<Token> {
    let mut result: Vec<Token> = Vec::with_capacity(tokens.len() + tokens.len() / 4);
    // The brackets that are open at this point, innermost last.
    let mut open_brackets: Vec<TokenKind> = Vec::new();

    for (token, &newline) in tokens.iter().zip(newline_before) {
        let inside_parens_or_brackets = matches!(
            open_brackets.last(),
            Some(TokenKind::LeftParen | TokenKind::LeftBracket)
        );
        let previous_ends = result
            .last()
            .is_some_and(|previous| ends_statement(previous.kind));
        if newline && previous_ends && !continues_line(token.kind) && !inside_parens_or_brackets {
            let end = result.last().map_or(0, |previous| previous.span.end);
            result.push(Token {
                kind: TokenKind::Semicolon { automatic: true },
                // An empty span right after the last token, so "expected ...
                // but found end of line" points at the end of that line.
                span: Span::new(end, end),
            });
        }

        match token.kind {
            TokenKind::LeftParen
            | TokenKind::LeftBracket
            | TokenKind::LeftBrace
            | TokenKind::InterpolationStart => open_brackets.push(token.kind),
            TokenKind::RightParen
            | TokenKind::RightBracket
            | TokenKind::RightBrace
            | TokenKind::InterpolationEnd => {
                open_brackets.pop();
            }
            _ => {}
        }
        result.push(*token);
    }
    result
}

/// Can a statement end with this token?
///
/// `>` and `?` are here because a type can end a line: `var xs: List<Int>`
/// and `var name: String?`.
fn ends_statement(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Identifier
            | TokenKind::Integer
            | TokenKind::Float
            | TokenKind::StringEnd
            | TokenKind::RightParen
            | TokenKind::RightBracket
            | TokenKind::RightBrace
            | TokenKind::Greater
            | TokenKind::Question
            | TokenKind::Keyword(
                Keyword::Return
                    | Keyword::Break
                    | Keyword::Continue
                    | Keyword::True
                    | Keyword::False
                    | Keyword::Null
                    | Keyword::This
            )
    )
}

/// Does a line that starts with this token continue the line before it?
fn continues_line(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Dot
            | TokenKind::RightParen
            | TokenKind::RightBracket
            | TokenKind::Keyword(Keyword::Else)
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::EqualEqual
            | TokenKind::BangEqual
            | TokenKind::Less
            | TokenKind::LessEqual
            | TokenKind::Greater
            | TokenKind::GreaterEqual
            | TokenKind::AndAnd
            | TokenKind::OrOr
            | TokenKind::DotDot
    )
}

#[cfg(test)]
mod tests;
