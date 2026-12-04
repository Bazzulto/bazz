//! `evaluate`, conditions of breakpoints: a small expression language over
//! the variables of a frame.
//!
//! Entry point: `Machine::evaluate_text`.
//!
//! The compiler needs the whole checked program to compile an expression,
//! and a program loaded from a bytecode file has no syntax tree, so the
//! debugger does not compile what you type. It reads it itself, over the
//! values the frame holds:
//!
//! ```text
//! literals    1  2.5  "text"  'c'  true  false  null
//! names       the variables, parameters, captured variables and globals
//!             in scope, `this`, and the fields of `this`
//! members     a.b       a field; Length of a String or List; Count of a
//!                       Dictionary, Set, Queue or Stack
//! elements    a[i]      a List or tuple element; a Dictionary value by key
//! operators   ! - * / % + - < <= > >= == != && ||   and ( )
//! ```
//!
//! It calls no method and no property of your program, so it cannot change
//! anything or run your code. `a.Area()` or `a.Area` of a computed property
//! is not supported; fields are.

use super::Debugger;
use crate::object::Object;
use crate::state::State;
use crate::value::Value;
use crate::vm::Machine;

/// A result: a value of the program, or text made while evaluating, which
/// is not on the heap.
#[derive(Clone, Debug)]
pub(super) enum Val {
    Value(Value),
    Text(String),
}

#[derive(Debug)]
enum Token {
    Number(String),
    Text(String),
    Char(char),
    Name(String),
    Symbol(&'static str),
}

const SYMBOLS: [&str; 20] = [
    "&&", "||", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%", "!", "(", ")", "[", "]",
    ".", ",",
];

fn tokens(text: &str) -> Result<Vec<Token>, String> {
    let characters: Vec<char> = text.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < characters.len() {
        let c = characters[at];
        if c.is_whitespace() {
            at += 1;
        } else if c.is_ascii_digit() {
            let start = at;
            while at < characters.len()
                && (characters[at].is_ascii_digit()
                    || (characters[at] == '.'
                        && characters.get(at + 1).is_some_and(char::is_ascii_digit)))
            {
                at += 1;
            }
            found.push(Token::Number(characters[start..at].iter().collect()));
        } else if c.is_alphabetic() || c == '_' {
            let start = at;
            while at < characters.len()
                && (characters[at].is_alphanumeric() || characters[at] == '_')
            {
                at += 1;
            }
            found.push(Token::Name(characters[start..at].iter().collect()));
        } else if c == '"' {
            let mut value = String::new();
            at += 1;
            loop {
                match characters.get(at) {
                    None => return Err("a String is not closed".into()),
                    Some('"') => break,
                    Some('\\') => {
                        at += 1;
                        value.push(match characters.get(at) {
                            Some('n') => '\n',
                            Some('t') => '\t',
                            Some(&other) => other,
                            None => return Err("a String is not closed".into()),
                        });
                    }
                    Some(&other) => value.push(other),
                }
                at += 1;
            }
            at += 1;
            found.push(Token::Text(value));
        } else if c == '\'' {
            match (characters.get(at + 1), characters.get(at + 2)) {
                (Some(&value), Some('\'')) => {
                    found.push(Token::Char(value));
                    at += 3;
                }
                _ => return Err("a Char is written 'a'".into()),
            }
        } else {
            let rest: String = characters[at..].iter().take(2).collect();
            let Some(symbol) = SYMBOLS.iter().find(|symbol| rest.starts_with(**symbol)) else {
                return Err(format!("unexpected `{c}`"));
            };
            found.push(Token::Symbol(symbol));
            at += symbol.chars().count();
        }
    }
    Ok(found)
}

struct Evaluation<'m, 'a> {
    machine: &'m Machine<'a>,
    frame: usize,
    tokens: Vec<Token>,
    at: usize,
}

impl<'a> Machine<'a> {
    /// Evaluates `text` in the frame at `frame` (a position of `frames`).
    pub(super) fn evaluate_text(
        &self,
        _debugger: &mut Debugger,
        frame: usize,
        text: &str,
    ) -> Result<Val, String> {
        let mut evaluation = Evaluation {
            machine: self,
            frame,
            tokens: tokens(text)?,
            at: 0,
        };
        if evaluation.tokens.is_empty() {
            return Err("there is nothing to evaluate".into());
        }
        let value = evaluation.or()?;
        match evaluation.tokens.get(evaluation.at) {
            None => Ok(value),
            Some(token) => Err(format!("unexpected {token:?}")),
        }
    }
}

impl Evaluation<'_, '_> {
    fn peek(&self) -> Option<&'static str> {
        match self.tokens.get(self.at) {
            Some(Token::Symbol(symbol)) => Some(symbol),
            _ => None,
        }
    }

    fn eat(&mut self, symbol: &str) -> bool {
        let found = self.peek() == Some(symbol);
        if found {
            self.at += 1;
        }
        found
    }

    fn or(&mut self) -> Result<Val, String> {
        let mut left = self.and()?;
        while self.eat("||") {
            let right = self.and()?;
            left = Val::Value(Value::Bool(self.truth(&left)? || self.truth(&right)?));
        }
        Ok(left)
    }

    fn and(&mut self) -> Result<Val, String> {
        let mut left = self.equality()?;
        while self.eat("&&") {
            let right = self.equality()?;
            left = Val::Value(Value::Bool(self.truth(&left)? && self.truth(&right)?));
        }
        Ok(left)
    }

    fn truth(&self, value: &Val) -> Result<bool, String> {
        match value {
            Val::Value(Value::Bool(truth)) => Ok(*truth),
            _ => Err("&& and || need Bools".into()),
        }
    }

    fn equality(&mut self) -> Result<Val, String> {
        let mut left = self.comparison()?;
        while let Some(operator @ ("==" | "!=")) = self.peek() {
            self.at += 1;
            let right = self.comparison()?;
            let same = self.equal(&left, &right);
            left = Val::Value(Value::Bool(same == (operator == "==")));
        }
        Ok(left)
    }

    fn comparison(&mut self) -> Result<Val, String> {
        let mut left = self.sum()?;
        while let Some(operator @ ("<" | "<=" | ">" | ">=")) = self.peek() {
            self.at += 1;
            let right = self.sum()?;
            let order = self.order(&left, &right)?;
            let truth = match operator {
                "<" => order.is_lt(),
                "<=" => order.is_le(),
                ">" => order.is_gt(),
                _ => order.is_ge(),
            };
            left = Val::Value(Value::Bool(truth));
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Val, String> {
        let mut left = self.product()?;
        while let Some(operator @ ("+" | "-")) = self.peek() {
            self.at += 1;
            let right = self.product()?;
            left = self.arithmetic(operator, &left, &right)?;
        }
        Ok(left)
    }

    fn product(&mut self) -> Result<Val, String> {
        let mut left = self.unary()?;
        while let Some(operator @ ("*" | "/" | "%")) = self.peek() {
            self.at += 1;
            let right = self.unary()?;
            left = self.arithmetic(operator, &left, &right)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Val, String> {
        if self.eat("!") {
            let value = self.unary()?;
            return Ok(Val::Value(Value::Bool(!self.truth(&value)?)));
        }
        if self.eat("-") {
            return match self.unary()? {
                Val::Value(Value::Int(number)) => Ok(Val::Value(Value::Int(
                    number.checked_neg().ok_or("the number overflows")?,
                ))),
                Val::Value(Value::Float(number)) => Ok(Val::Value(Value::Float(-number))),
                _ => Err("- needs a number".into()),
            };
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Val, String> {
        let mut value = self.primary()?;
        loop {
            if self.eat(".") {
                let Some(Token::Name(name)) = self.tokens.get(self.at) else {
                    return Err("a name must follow the `.`".into());
                };
                let name = name.clone();
                self.at += 1;
                value = self.member(&value, &name)?;
            } else if self.eat("[") {
                let index = self.or()?;
                if !self.eat("]") {
                    return Err("`]` is missing".into());
                }
                value = self.element(&value, &index)?;
            } else {
                return Ok(value);
            }
        }
    }

    fn primary(&mut self) -> Result<Val, String> {
        let Some(token) = self.tokens.get(self.at) else {
            return Err("the expression ends too soon".into());
        };
        self.at += 1;
        match token {
            Token::Number(text) => {
                let bad = || format!("{text} is not a number");
                match text.contains('.') {
                    true => text.parse().map(Value::Float).map_err(|_| bad()),
                    false => text.parse().map(Value::Int).map_err(|_| bad()),
                }
                .map(Val::Value)
            }
            Token::Text(text) => Ok(Val::Text(text.clone())),
            Token::Char(character) => Ok(Val::Value(Value::Char(*character))),
            Token::Name(name) => match name.as_str() {
                "true" => Ok(Val::Value(Value::Bool(true))),
                "false" => Ok(Val::Value(Value::Bool(false))),
                "null" => Ok(Val::Value(Value::Null)),
                _ => {
                    let name = name.clone();
                    self.name(&name)
                }
            },
            Token::Symbol("(") => {
                let value = self.or()?;
                match self.eat(")") {
                    true => Ok(value),
                    false => Err("`)` is missing".into()),
                }
            }
            Token::Symbol(symbol) => Err(format!("unexpected `{symbol}`")),
        }
    }

    // ----- Names and members -----

    fn name(&self, name: &str) -> Result<Val, String> {
        let machine = self.machine;
        if let Some((_, value, _)) = machine
            .visible(self.frame)
            .into_iter()
            .rev()
            .find(|(candidate, _, _)| candidate == name)
        {
            return Ok(Val::Value(value));
        }
        let running = &machine.frames[self.frame];
        if name == "this" {
            return running
                .this
                .map(Val::Value)
                .ok_or_else(|| "there is no `this` here".into());
        }
        if let Some(this) = running.this {
            if let Some((_, value)) = machine.children(this).into_iter().find(|(n, _)| n == name) {
                return Ok(Val::Value(value));
            }
        }
        let globals = machine.code.global_symbols.iter().zip(&machine.globals);
        for (&symbol, &value) in globals {
            if machine.program.symbol(symbol).name == name {
                return Ok(Val::Value(value));
            }
        }
        Err(format!("`{name}` is not a variable here"))
    }

    fn member(&self, value: &Val, name: &str) -> Result<Val, String> {
        let machine = self.machine;
        let Val::Value(value) = *value else {
            // A String made by the expression: only its length.
            return match (value, name) {
                (Val::Text(text), "Length") => {
                    Ok(Val::Value(Value::Int(text.chars().count() as i64)))
                }
                _ => Err(format!("a String has no field `{name}`")),
            };
        };
        if value.handle().is_none() {
            return match value {
                Value::Null => Err(format!("cannot read `{name}` of null")),
                _ => Err(format!("this value has no member `{name}`")),
            };
        }
        let count = |n: usize| Ok(Val::Value(Value::Int(n as i64)));
        match (machine.heap.get(value.handle().expect("a handle")), name) {
            (Object::String(text), "Length") => return count(text.chars().count()),
            (Object::List { items, .. }, "Length") => return count(items.len()),
            (Object::Tuple { items, .. }, "Length") => return count(items.len()),
            (Object::Instance { .. }, "Count") => match machine.state_of(value) {
                Some(State::Table(table)) => return count(table.len()),
                Some(State::Items(items)) => return count(items.len()),
                _ => {}
            },
            _ => {}
        }
        machine
            .children(value)
            .into_iter()
            .find(|(field, _)| field == name)
            .map(|(_, field)| Val::Value(field))
            .ok_or_else(|| {
                format!("there is no field `{name}` (methods and properties cannot be called here)")
            })
    }

    fn element(&self, value: &Val, index: &Val) -> Result<Val, String> {
        let machine = self.machine;
        let Val::Value(value) = *value else {
            return Err("a String cannot be indexed here: use Length".into());
        };
        let Some(handle) = value.handle() else {
            return Err("this value has no elements".into());
        };
        if let (
            Val::Value(Value::Int(at)),
            Object::List { items, .. } | Object::Tuple { items, .. },
        ) = (index, machine.heap.get(handle))
        {
            return usize::try_from(*at)
                .ok()
                .and_then(|at| items.get(at))
                .map(|&item| Val::Value(item))
                .ok_or_else(|| format!("{at} is out of range"));
        }
        if let Some(State::Table(table)) = machine.state_of(value) {
            return table
                .live()
                .find(|entry| self.equal(&Val::Value(entry.key), index))
                .map(|entry| Val::Value(entry.value))
                .ok_or_else(|| "the key is not in the Dictionary".into());
        }
        Err("this value cannot be indexed like that".into())
    }

    // ----- Operators -----

    fn number(&self, value: &Val) -> Option<(f64, Option<i128>)> {
        match value {
            Val::Value(Value::Int(n)) => Some((*n as f64, Some(*n as i128))),
            Val::Value(Value::Sized(_, n)) => Some((*n as f64, Some(*n))),
            Val::Value(Value::Float(n)) => Some((*n, None)),
            Val::Value(Value::Float32(n)) => Some(((*n).into(), None)),
            _ => None,
        }
    }

    fn text<'t>(&'t self, value: &'t Val) -> Option<&'t str> {
        match value {
            Val::Text(text) => Some(text),
            Val::Value(value) => match self.machine.object(*value) {
                Some((_, Object::String(text))) => Some(text),
                _ => None,
            },
        }
    }

    fn equal(&self, left: &Val, right: &Val) -> bool {
        if let (Some(a), Some(b)) = (self.text(left), self.text(right)) {
            return a == b;
        }
        if let (Some((a, ai)), Some((b, bi))) = (self.number(left), self.number(right)) {
            return match (ai, bi) {
                (Some(a), Some(b)) => a == b,
                _ => a == b,
            };
        }
        match (left, right) {
            (Val::Value(Value::Null), Val::Value(Value::Null)) => true,
            (Val::Value(Value::Bool(a)), Val::Value(Value::Bool(b))) => a == b,
            (Val::Value(Value::Char(a)), Val::Value(Value::Char(b))) => a == b,
            (Val::Value(Value::Enum(a)), Val::Value(Value::Enum(b))) => a == b,
            (Val::Value(a), Val::Value(b)) => match (a.handle(), b.handle()) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            },
            _ => false,
        }
    }

    fn order(&self, left: &Val, right: &Val) -> Result<std::cmp::Ordering, String> {
        if let (Some(a), Some(b)) = (self.text(left), self.text(right)) {
            return Ok(a.cmp(b));
        }
        if let (Some((a, ai)), Some((b, bi))) = (self.number(left), self.number(right)) {
            return match (ai, bi) {
                (Some(a), Some(b)) => Ok(a.cmp(&b)),
                _ => a
                    .partial_cmp(&b)
                    .ok_or_else(|| "NaN cannot be compared".into()),
            };
        }
        match (left, right) {
            (Val::Value(Value::Char(a)), Val::Value(Value::Char(b))) => Ok(a.cmp(b)),
            _ => Err("only numbers, Strings and Chars can be compared with < and >".into()),
        }
    }

    fn arithmetic(&self, operator: &str, left: &Val, right: &Val) -> Result<Val, String> {
        if operator == "+" {
            if let (Some(a), Some(b)) = (self.text(left), self.text(right)) {
                return Ok(Val::Text(format!("{a}{b}")));
            }
        }
        let (Some((a, ai)), Some((b, bi))) = (self.number(left), self.number(right)) else {
            return Err(format!("{operator} needs two numbers"));
        };
        if let (Some(a), Some(b)) = (ai, bi) {
            let result = match operator {
                "+" => a.checked_add(b),
                "-" => a.checked_sub(b),
                "*" => a.checked_mul(b),
                "/" | "%" if b == 0 => return Err("division by zero".into()),
                "/" => a.checked_div(b),
                _ => a.checked_rem(b),
            };
            return match result.and_then(|n| i64::try_from(n).ok()) {
                Some(n) => Ok(Val::Value(Value::Int(n))),
                None => Err("the number overflows".into()),
            };
        }
        let result = match operator {
            "+" => a + b,
            "-" => a - b,
            "*" => a * b,
            "/" => a / b,
            _ => a % b,
        };
        Ok(Val::Value(Value::Float(result)))
    }
}
