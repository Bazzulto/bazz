//! A reader for the part of TOML that project and solution files use.
//!
//! Entry point: `parse`, which turns the text of a `.bazzproj` or a
//! `.bazzsln` into a `Document`: its `key = value` lines, each with the
//! span of its key and of its value, so a later mistake ("`kind` must be
//! `exe` or `library`") can point at the exact text.
//!
//! TOML (<https://toml.io>) is a small configuration format: lines of
//! `key = value`, `#` comments, strings in quotes, arrays in brackets.
//! Bazz has no dependencies, so it reads TOML itself, and it reads only
//! what its files need:
//!
//! - strings, `"basic"` (with escapes such as `\n`) and `'literal'`;
//! - arrays, on one line or several, with a comma after the last element
//!   or not;
//! - comments, blank lines, and keys bare (`name`), quoted (`"name"`) or
//!   dotted (`a.b`).
//!
//! Anything else that is valid TOML, a number, `true`, a date, an inline
//! table `{ ... }` or a table header `[section]`, is still read, so the
//! mistake can be named: no key of a project takes a number, and no file
//! has tables. Only text that is not TOML at all is error E0100 here.
//!
//! Why not a TOML library? The compiler has none on purpose (CLAUDE.md:
//! std only), and this part of TOML is a few hundred lines that a reader can
//! follow in one sitting.

use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

/// A TOML file, read.
#[derive(Debug, PartialEq)]
pub struct Document {
    /// Every `key = value` line, in file order. A key is never twice.
    pub entries: Vec<Entry>,
    /// Every table header, `[name]` or `[[name]]`, with its name.
    pub tables: Vec<(String, Span)>,
}

/// One `key = value` line.
#[derive(Debug, PartialEq)]
pub struct Entry {
    /// The key, dotted parts joined with `.`.
    pub key: String,
    pub key_span: Span,
    pub value: Value,
    /// The value as written, quotes and brackets included.
    pub span: Span,
}

#[derive(Debug, PartialEq)]
pub enum Value {
    String(String),
    Array(Vec<Element>),
    /// A value the files never take, by what it is: "a number",
    /// "`true` or `false`", "an inline table", "a multi-line string".
    Other(&'static str),
}

/// One element of an array.
#[derive(Debug, PartialEq)]
pub struct Element {
    pub value: Value,
    pub span: Span,
}

/// E0100: the text is not TOML. `span` is the place where reading stopped.
fn not_toml(span: Span, message: &str, label: &str, help: &str) -> Diagnostic {
    Diagnostic::error("E0100", message, span, label).with_help(help)
}

/// Reads a whole file. The first mistake stops it: after text that is not
/// TOML, the rest of the line cannot be trusted.
pub fn parse(source: &str) -> Result<Document, Diagnostic> {
    let mut reader = Reader { source, at: 0 };
    let mut document = Document {
        entries: Vec::new(),
        tables: Vec::new(),
    };
    loop {
        reader.skip_blanks();
        match reader.peek() {
            None => return Ok(document),
            Some(b'\n' | b'\r' | b'#') => {}
            Some(b'[') => document.tables.push(reader.table_header()?),
            Some(_) => {
                let entry = reader.entry()?;
                if let Some(first) = document.entries.iter().find(|e| e.key == entry.key) {
                    let line = first.key_span.start_position(source).line;
                    return Err(not_toml(
                        entry.key_span,
                        &format!("`{}` is written twice", entry.key),
                        &format!("the first `{}` is on line {line}", entry.key),
                        "keep one of them: in TOML a key has one value",
                    ));
                }
                document.entries.push(entry);
            }
        }
        reader.end_of_line()?;
    }
}

struct Reader<'a> {
    source: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.as_bytes().get(self.at).copied()
    }

    /// The one character the reader is at, for a caret; nothing at the end.
    fn here(&self) -> Span {
        let width = self.source[self.at..]
            .chars()
            .next()
            .map_or(0, char::len_utf8);
        Span::new(self.at, self.at + width)
    }

    /// Spaces and tabs, but not line ends: in TOML a line end ends a
    /// `key = value`.
    fn skip_blanks(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }

    /// Blanks, comments and line ends, as between the elements of an array.
    fn skip_blanks_and_lines(&mut self) {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => self.at += 1,
                Some(b'#') => self.skip_comment(),
                _ => return,
            }
        }
    }

    fn skip_comment(&mut self) {
        while !matches!(self.peek(), None | Some(b'\n')) {
            self.at += 1;
        }
    }

    /// After a value or a header: blanks, maybe a comment, then the end of
    /// the line or of the file.
    fn end_of_line(&mut self) -> Result<(), Diagnostic> {
        self.skip_blanks();
        if self.peek() == Some(b'#') {
            self.skip_comment();
        }
        if self.source[self.at..].starts_with("\r\n") {
            self.at += 2;
            return Ok(());
        }
        match self.peek() {
            None => Ok(()),
            Some(b'\n') => {
                self.at += 1;
                Ok(())
            }
            Some(_) => Err(not_toml(
                self.here(),
                "a line has more after its value",
                "this comes after the value",
                "write one `key = value` on each line; a comment starts with `#`",
            )),
        }
    }

    /// `[name]` or `[[name]]`, the start of a table.
    fn table_header(&mut self) -> Result<(String, Span), Diagnostic> {
        let start = self.at;
        let double = self.source[self.at..].starts_with("[[");
        self.at += if double { 2 } else { 1 };
        self.skip_blanks();
        let (name, _) = self.key()?;
        self.skip_blanks();
        let close = if double { "]]" } else { "]" };
        if !self.source[self.at..].starts_with(close) {
            return Err(not_toml(
                self.here(),
                "a table header is not closed",
                &format!("`{close}` was expected here"),
                &format!("write the header as `[{name}]`"),
            ));
        }
        self.at += close.len();
        Ok((name, Span::new(start, self.at)))
    }

    fn entry(&mut self) -> Result<Entry, Diagnostic> {
        let (key, key_span) = self.key()?;
        self.skip_blanks();
        if self.peek() != Some(b'=') {
            return Err(not_toml(
                self.here(),
                &format!("`{key}` has no `=` after it"),
                "`=` was expected here",
                &format!("write `{key} = \"value\"`"),
            ));
        }
        self.at += 1;
        self.skip_blanks();
        let (value, span) = self.value(false)?;
        Ok(Entry {
            key,
            key_span,
            value,
            span,
        })
    }

    /// A key: parts that are bare (`name`) or quoted (`"name"`), joined by
    /// dots.
    fn key(&mut self) -> Result<(String, Span), Diagnostic> {
        let start = self.at;
        let mut parts = Vec::new();
        loop {
            let part = match self.peek() {
                Some(b'"') => self.basic_string()?,
                Some(b'\'') => self.literal_string()?,
                _ => {
                    let from = self.at;
                    while self
                        .peek()
                        .is_some_and(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
                    {
                        self.at += 1;
                    }
                    if from == self.at {
                        return Err(not_toml(
                            self.here(),
                            "a key was expected",
                            "this cannot start a key",
                            "a line is `key = value`, such as `name = \"App\"`, or a comment that starts with `#`",
                        ));
                    }
                    self.source[from..self.at].to_string()
                }
            };
            parts.push(part);
            let before_blanks = self.at;
            self.skip_blanks();
            if self.peek() != Some(b'.') {
                self.at = before_blanks;
                return Ok((parts.join("."), Span::new(start, self.at)));
            }
            self.at += 1;
            self.skip_blanks();
        }
    }

    /// A value. Inside an array, a `,` or `]` also ends a value the files
    /// never take, such as a number.
    fn value(&mut self, in_array: bool) -> Result<(Value, Span), Diagnostic> {
        let start = self.at;
        let value = match self.peek() {
            Some(b'"') if self.source[self.at..].starts_with("\"\"\"") => {
                self.multi_line_string("\"\"\"")?
            }
            Some(b'\'') if self.source[self.at..].starts_with("'''") => {
                self.multi_line_string("'''")?
            }
            Some(b'"') => Value::String(self.basic_string()?),
            Some(b'\'') => Value::String(self.literal_string()?),
            Some(b'[') => self.array()?,
            Some(b'{') => {
                self.skip_nested(b'{', b'}')?;
                Value::Other("an inline table")
            }
            None | Some(b'\n' | b'\r' | b'#') => {
                return Err(not_toml(
                    self.here(),
                    "a value was expected",
                    "the line ends here",
                    "give the key a value, such as `\"App\"`",
                ));
            }
            Some(_) => {
                let from = self.at;
                while !matches!(
                    self.peek(),
                    None | Some(b'\n' | b'\r' | b'#' | b' ' | b'\t')
                ) && !(in_array && matches!(self.peek(), Some(b',' | b']')))
                {
                    self.at += 1;
                }
                let word = &self.source[from..self.at];
                match word.as_bytes()[0] {
                    _ if word == "true" || word == "false" => Value::Other("`true` or `false`"),
                    b'0'..=b'9' | b'+' | b'-' => Value::Other("a number"),
                    _ if word == "inf" || word == "nan" => Value::Other("a number"),
                    _ => {
                        return Err(not_toml(
                            Span::new(from, self.at),
                            &format!("`{word}` is not a TOML value"),
                            "this is not a value",
                            &format!("put text in quotes: `\"{word}\"`"),
                        ));
                    }
                }
            }
        };
        Ok((value, Span::new(start, self.at)))
    }

    fn array(&mut self) -> Result<Value, Diagnostic> {
        let open = self.here();
        self.at += 1;
        let mut elements = Vec::new();
        loop {
            self.skip_blanks_and_lines();
            match self.peek() {
                Some(b']') => {
                    self.at += 1;
                    return Ok(Value::Array(elements));
                }
                None => {
                    return Err(not_toml(
                        open,
                        "an array is not closed",
                        "this `[` has no `]`",
                        "close the array with `]`",
                    ))
                }
                _ => {}
            }
            let (value, span) = self.value(true)?;
            let value = match value {
                Value::Array(_) => Value::Other("an array"),
                value => value,
            };
            elements.push(Element { value, span });
            self.skip_blanks_and_lines();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {}
                _ => {
                    return Err(not_toml(
                        self.here(),
                        "the elements of an array need a `,` between them",
                        "`,` or `]` was expected here",
                        "write the array as `[\"a\", \"b\"]`",
                    ))
                }
            }
        }
    }

    /// Skips a bracketed value with what it holds, such as `{ a = 1 }`,
    /// quotes included, so a `}` in a string does not end it.
    fn skip_nested(&mut self, open: u8, close: u8) -> Result<(), Diagnostic> {
        let start = self.here();
        let mut depth = 0;
        while let Some(c) = self.peek() {
            match c {
                b'"' => {
                    self.basic_string()?;
                    continue;
                }
                b'\'' => {
                    self.literal_string()?;
                    continue;
                }
                _ if c == open => depth += 1,
                _ if c == close => {
                    depth -= 1;
                    if depth == 0 {
                        self.at += 1;
                        return Ok(());
                    }
                }
                _ => {}
            }
            self.at += 1;
        }
        Err(not_toml(
            start,
            "a `{` is not closed",
            "this `{` has no `}`",
            "close it with `}`",
        ))
    }

    fn multi_line_string(&mut self, quotes: &str) -> Result<Value, Diagnostic> {
        let start = self.here();
        match self.source[self.at + 3..].find(quotes) {
            Some(length) => {
                self.at += 3 + length + 3;
                Ok(Value::Other("a multi-line string"))
            }
            None => Err(not_toml(
                start,
                "a multi-line string is not closed",
                &format!("this {quotes} has no closing {quotes}"),
                &format!("close it with {quotes}"),
            )),
        }
    }

    /// `"text"`, with the escapes of TOML: `\"`, `\\`, `\n`, `\t`, `\r`,
    /// `\b`, `\f`, `\uXXXX` and `\UXXXXXXXX`.
    fn basic_string(&mut self) -> Result<String, Diagnostic> {
        let open = self.here();
        self.at += 1;
        let mut text = String::new();
        loop {
            let Some(c) = self.source[self.at..].chars().next() else {
                return Err(unclosed(open));
            };
            match c {
                '"' => {
                    self.at += 1;
                    return Ok(text);
                }
                '\n' => return Err(unclosed(open)),
                '\\' => {
                    let escape_start = self.at;
                    self.at += 1;
                    let escape = self.peek().map(char::from);
                    self.at += 1;
                    let simple = match escape {
                        Some('"') => Some('"'),
                        Some('\\') => Some('\\'),
                        Some('n') => Some('\n'),
                        Some('t') => Some('\t'),
                        Some('r') => Some('\r'),
                        Some('b') => Some('\u{8}'),
                        Some('f') => Some('\u{c}'),
                        _ => None,
                    };
                    let digits = match escape {
                        Some('u') => 4,
                        Some('U') => 8,
                        _ => 0,
                    };
                    let unicode = (digits > 0)
                        .then(|| self.source.get(self.at..self.at + digits))
                        .flatten()
                        .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                        .and_then(char::from_u32);
                    match (simple, unicode) {
                        (Some(c), _) => text.push(c),
                        (None, Some(c)) => {
                            text.push(c);
                            self.at += digits;
                        }
                        (None, None) => {
                            let end = (self.at.min(self.source.len())..=self.source.len())
                                .find(|&end| self.source.is_char_boundary(end))
                                .unwrap_or(self.source.len());
                            return Err(not_toml(
                                Span::new(escape_start, end),
                                "a string has an escape TOML does not know",
                                "this escape",
                                "write `\\\\` for a backslash, or use a literal string in single quotes: 'C:\\path'",
                            ));
                        }
                    }
                }
                c => {
                    text.push(c);
                    self.at += c.len_utf8();
                }
            }
        }
    }

    /// `'text'`: every character as written, no escapes.
    fn literal_string(&mut self) -> Result<String, Diagnostic> {
        let open = self.here();
        self.at += 1;
        let rest = &self.source[self.at..];
        match rest.find(['\'', '\n']) {
            Some(end) if rest.as_bytes()[end] == b'\'' => {
                self.at += end + 1;
                Ok(rest[..end].to_string())
            }
            _ => Err(unclosed(open)),
        }
    }
}

fn unclosed(open: Span) -> Diagnostic {
    not_toml(
        open,
        "a string is not closed on its line",
        "this string starts here",
        "end it with the same quote it starts with, on the same line",
    )
}

#[cfg(test)]
mod tests;
