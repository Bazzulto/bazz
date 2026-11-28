//! Strings and characters: the text between quotes.
//!
//! Entry points: `Lexer::string_part` (the inside of a `"..."`, one run of
//! text or one interpolation at a time) and `Lexer::character` (a `'a'`).
//! Both check their escapes here and leave them as written in the token:
//! the parser decodes them (spec chapter 2, "Strings" and "Characters").

use super::{Interpolation, Lexer, Mode};
use crate::diagnostic::Diagnostic;
use crate::span::Span;
use crate::token::TokenKind;

impl Lexer<'_> {
    /// Reads the inside of a string up to its end, an escape it cannot
    /// accept, or the next `{`.
    ///
    /// Literal text becomes `StringText` tokens. Escapes such as `\n` stay
    /// inside the text as written: the parser turns them into characters.
    /// The lexer only checks that each escape is one Bazz knows.
    pub(super) fn string_part(&mut self) {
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
                Some('\\') => self.escape(false),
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
    /// literal is unclosed, and its reader reports that instead.
    ///
    /// A character literal knows one escape more than a string, `\'`, for
    /// the quote that would otherwise end it (`in_char`).
    fn escape(&mut self, in_char: bool) {
        let start = self.position;
        self.bump();
        match self.peek() {
            None | Some('\n') => {}
            Some('n' | 't' | '"' | '\\' | '{' | '}') => {
                self.bump();
            }
            Some('\'') if in_char => {
                self.bump();
            }
            Some(other) => {
                self.bump();
                let known = match in_char {
                    true => "\\n \\t \\\" \\\\ \\{ \\} \\'",
                    false => "\\n \\t \\\" \\\\ \\{ \\}",
                };
                self.report(
                    Diagnostic::error(
                        "E0003",
                        format!("`\\{}` is not a valid escape", other.escape_debug()),
                        Span::new(start, self.position),
                        "unknown escape sequence",
                    )
                    .with_help(format!(
                        "use one of {known}; for a backslash itself, write `\\\\`"
                    )),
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

    /// Reads a character literal, `'a'` or `'\n'`: exactly one character
    /// between single quotes (spec chapter 2, "Characters").
    ///
    /// The whole literal is read first, up to its closing `'` or the end of
    /// the line, and only then counted. So `'ab'` is one mistake with a
    /// clear message, not a character followed by a mysterious name.
    pub(super) fn character(&mut self) {
        let start = self.position;
        self.bump();
        let mut count = 0;
        let closed = loop {
            match self.peek() {
                None | Some('\n') => break false,
                Some('\'') => {
                    self.bump();
                    break true;
                }
                Some('\\') => {
                    self.escape(true);
                    count += 1;
                }
                Some(_) => {
                    self.bump();
                    count += 1;
                }
            }
        };
        let span = Span::new(start, self.position);
        self.emit(TokenKind::Char, start);
        let written = span.text(self.source);
        let diagnostic = match (closed, count) {
            (false, _) => Diagnostic::error(
                "E0064",
                "this character literal is not closed on its line",
                span,
                "the character starts here",
            )
            .with_help("add the closing `'`; for text, use double quotes: \"...\""),
            (true, 0) => Diagnostic::error(
                "E0064",
                "this character literal is empty",
                span,
                "a Char holds exactly one character",
            )
            .with_help("write one character between the quotes, such as `' '` for a space"),
            (true, 1) => return,
            (true, _) => {
                let inside = &written[1..written.len() - 1];
                Diagnostic::error(
                    "E0064",
                    format!("`{written}` holds {count} characters, but a Char holds one"),
                    span,
                    "single quotes make one Char",
                )
                .with_help(format!("for text, use double quotes: \"{inside}\""))
            }
        };
        self.report(diagnostic);
    }
}
