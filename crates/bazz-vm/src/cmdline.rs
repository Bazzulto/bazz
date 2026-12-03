//! The engine of `Bazzulto.CommandLine` (spec chapter 27): what a command
//! defines, how a list of arguments is read against it, and the help text.
//!
//! Entry points: `Spec::add`, `Spec::parse` and `Spec::help`. Nothing here
//! knows about Bazz values: the natives (`vm/library/natives/commandline.rs`)
//! turn Strings in and out, so these functions are plain Rust and have
//! their own tests (`cmdline/tests.rs`).

use std::collections::{HashMap, HashSet};

#[derive(Clone)]
enum Kind {
    Flag,
    Option {
        default: Option<String>,
        repeatable: bool,
    },
    Positional {
        required: bool,
    },
    Variadic,
}

#[derive(Clone)]
struct Item {
    name: String,
    short: Option<char>,
    description: String,
    kind: Kind,
}

/// What a `Command` defines.
#[derive(Clone, Default)]
pub struct Spec {
    pub name: String,
    pub description: String,
    pub version: Option<String>,
    items: Vec<Item>,
}

/// What reading arguments found. `values` holds the options and the
/// positionals by name; `flags` the flags that were given.
#[derive(Default)]
pub struct Outcome {
    pub error: Option<String>,
    pub help: bool,
    pub version: bool,
    flags: HashSet<String>,
    values: HashMap<String, Vec<String>>,
    pub positionals: Vec<String>,
}

/// What a getter asks about a name.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Flag,
    Option,
    Positional,
    /// A repeatable option or the variadic positional.
    Several,
    /// An option or a fixed positional: what `GetInt` and the like read.
    Single,
}

fn shown(text: &str) -> String {
    format!("\"{text}\"")
}

fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl Spec {
    pub fn new(name: String, description: String) -> Spec {
        Spec {
            name,
            description,
            ..Spec::default()
        }
    }
}

impl Outcome {
    pub fn flag(&self, name: &str) -> bool {
        self.flags.contains(name)
    }

    pub fn values(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }
}

impl Spec {
    /// Defines a flag, option or positional. The messages are the
    /// `ArgumentError`s of spec chapter 27, "Defining a command".
    fn define(
        &mut self,
        name: &str,
        short: Option<&str>,
        description: &str,
        kind: Kind,
    ) -> Result<(), String> {
        if !valid_name(name) {
            return Err(format!(
                "{} is not a valid name: use lowercase letters, digits and -, starting with a letter",
                shown(name)
            ));
        }
        if name == "help" || name == "version" {
            return Err(format!("the name {} is reserved", shown(name)));
        }
        if self.items.iter().any(|item| item.name == name) {
            return Err(format!("the name {} is already used", shown(name)));
        }
        let short = match short {
            None => None,
            Some(text) => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_alphabetic() => Some(c),
                    _ => {
                        return Err(format!(
                            "{} is not a valid short name: use one letter",
                            shown(text)
                        ))
                    }
                }
            }
        };
        if let Some(c) = short {
            if c == 'h' {
                return Err(format!("the short name {} is reserved", shown("h")));
            }
            if self.items.iter().any(|item| item.short == Some(c)) {
                return Err(format!(
                    "the short name {} is already used",
                    shown(&c.to_string())
                ));
            }
        }
        let last = self.items.last().map(|item| item.kind.clone());
        match (&kind, last) {
            (Kind::Positional { .. } | Kind::Variadic, Some(Kind::Variadic)) => {
                let variadic = self.items.last().expect("one").name.clone();
                return Err(format!(
                    "the positional {} cannot follow the variadic positional {}",
                    shown(name),
                    shown(&variadic)
                ));
            }
            (Kind::Positional { required: true }, _) if self.has_optional_positional() => {
                return Err(format!(
                    "the required positional {} cannot follow an optional one",
                    shown(name)
                ));
            }
            _ => {}
        }
        self.items.push(Item {
            name: name.into(),
            short,
            description: description.into(),
            kind,
        });
        Ok(())
    }

    fn has_optional_positional(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item.kind, Kind::Positional { required: false }))
    }

    pub fn add_flag(
        &mut self,
        name: &str,
        short: Option<&str>,
        description: &str,
    ) -> Result<(), String> {
        self.define(name, short, description, Kind::Flag)
    }

    pub fn add_option(
        &mut self,
        name: &str,
        short: Option<&str>,
        description: &str,
        default: Option<String>,
        repeatable: bool,
    ) -> Result<(), String> {
        let kind = Kind::Option {
            default,
            repeatable,
        };
        self.define(name, short, description, kind)
    }

    pub fn add_positional(
        &mut self,
        name: &str,
        description: &str,
        required: bool,
    ) -> Result<(), String> {
        self.define(name, None, description, Kind::Positional { required })
    }

    pub fn add_variadic(&mut self, name: &str, description: &str) -> Result<(), String> {
        self.define(name, None, description, Kind::Variadic)
    }

    /// Whether a getter may ask `ask` about `name`: `Err` is the message of
    /// the `ArgumentError`.
    pub fn check_getter(&self, name: &str, ask: Ask) -> Result<(), String> {
        let Some(item) = self.items.iter().find(|item| item.name == name) else {
            return Err(format!("{} is not defined in this command", shown(name)));
        };
        let (ok, what) = match (ask, &item.kind) {
            (Ask::Flag, Kind::Flag) => (true, "a flag"),
            (Ask::Flag, _) => (false, "a flag"),
            (Ask::Option, Kind::Option { .. }) => (true, "an option"),
            (Ask::Option, _) => (false, "an option"),
            (Ask::Positional, Kind::Positional { .. }) => (true, "a positional"),
            (Ask::Positional, _) => (false, "a positional"),
            (
                Ask::Several,
                Kind::Option {
                    repeatable: true, ..
                }
                | Kind::Variadic,
            ) => (true, ""),
            (Ask::Several, _) => {
                return Err(format!("{} does not take several values", shown(name)))
            }
            (
                Ask::Single,
                Kind::Option {
                    repeatable: false, ..
                }
                | Kind::Positional { .. },
            ) => (true, ""),
            (Ask::Single, _) => {
                return Err(format!("{} does not hold a single value", shown(name)))
            }
        };
        if ok {
            Ok(())
        } else {
            Err(format!("{} is not {what}", shown(name)))
        }
    }

    /// The default of an option, as `GetValue` gives it when the option is
    /// not on the command line.
    pub fn default_of(&self, name: &str) -> Option<&str> {
        self.items
            .iter()
            .find(|item| item.name == name)
            .and_then(|item| match &item.kind {
                Kind::Option { default, .. } => default.as_deref(),
                _ => None,
            })
    }

    fn long(&self, name: &str) -> Option<&Item> {
        self.items
            .iter()
            .find(|item| item.name == name && matches!(item.kind, Kind::Flag | Kind::Option { .. }))
    }

    fn short(&self, c: char) -> Option<&Item> {
        self.items.iter().find(|item| item.short == Some(c))
    }

    /// Reads `arguments` against the definitions: the rules of spec chapter
    /// 27, "Reading the arguments". The first mistake stops it.
    pub fn parse(&self, arguments: &[String]) -> Outcome {
        let mut found = Outcome::default();
        if let Err(message) = self.read(arguments, &mut found) {
            found.error = Some(message);
        }
        found
    }

    fn read(&self, arguments: &[String], found: &mut Outcome) -> Result<(), String> {
        let mut index = 0;
        let mut loose: Vec<&str> = Vec::new();
        while index < arguments.len() {
            let argument = arguments[index].as_str();
            index += 1;
            if argument == "--" {
                loose.extend(arguments[index..].iter().map(String::as_str));
                break;
            }
            if let Some(rest) = argument.strip_prefix("--") {
                let (name, inline) = match rest.split_once('=') {
                    Some((name, value)) => (name, Some(value)),
                    None => (rest, None),
                };
                if name == "help" && inline.is_none() {
                    found.help = true;
                    return Ok(());
                }
                if name == "version" && inline.is_none() && self.version.is_some() {
                    found.version = true;
                    return Ok(());
                }
                let item = self
                    .long(name)
                    .ok_or_else(|| format!("unknown option --{name}"))?;
                self.take(item, inline, arguments, &mut index, found)?;
            } else if argument.len() > 1 && argument.starts_with('-') && !is_number(argument) {
                let cluster: Vec<char> = argument[1..].chars().collect();
                for (at, &c) in cluster.iter().enumerate() {
                    if c == 'h' {
                        found.help = true;
                        return Ok(());
                    }
                    let item = self
                        .short(c)
                        .ok_or_else(|| format!("unknown option -{c}"))?;
                    if matches!(item.kind, Kind::Option { .. }) {
                        let rest: String = cluster[at + 1..].iter().collect();
                        let inline = (!rest.is_empty()).then_some(rest.as_str());
                        self.take(item, inline, arguments, &mut index, found)?;
                        break;
                    }
                    self.take(item, None, arguments, &mut index, found)?;
                }
            } else {
                loose.push(argument);
            }
        }
        self.bind_positionals(&loose, found)
    }

    /// A flag is set, or an option takes its value: from `=`, from what is
    /// left of a cluster, or from the next argument, whatever it looks like.
    fn take(
        &self,
        item: &Item,
        inline: Option<&str>,
        arguments: &[String],
        index: &mut usize,
        found: &mut Outcome,
    ) -> Result<(), String> {
        match &item.kind {
            Kind::Flag => {
                if inline.is_some() {
                    return Err(format!("--{} takes no value", item.name));
                }
                found.flags.insert(item.name.clone());
            }
            Kind::Option { repeatable, .. } => {
                let value = match inline {
                    Some(value) => value.to_string(),
                    None => match arguments.get(*index) {
                        Some(next) => {
                            *index += 1;
                            next.clone()
                        }
                        None => return Err(format!("--{} needs a value", item.name)),
                    },
                };
                let values = found.values.entry(item.name.clone()).or_default();
                if !values.is_empty() && !repeatable {
                    return Err(format!("--{} was given twice", item.name));
                }
                values.push(value);
            }
            _ => unreachable!("only flags and options are named on the command line"),
        }
        Ok(())
    }

    fn bind_positionals(&self, loose: &[&str], found: &mut Outcome) -> Result<(), String> {
        found.positionals = loose.iter().map(|text| text.to_string()).collect();
        let mut next = 0;
        for item in &self.items {
            match &item.kind {
                Kind::Positional { required } => match loose.get(next) {
                    Some(text) => {
                        found
                            .values
                            .insert(item.name.clone(), vec![text.to_string()]);
                        next += 1;
                    }
                    None if *required => {
                        return Err(format!("missing the required argument <{}>", item.name))
                    }
                    None => {}
                },
                Kind::Variadic => {
                    let rest = loose[next.min(loose.len())..].iter().map(|t| t.to_string());
                    found.values.insert(item.name.clone(), rest.collect());
                    next = loose.len();
                }
                _ => {}
            }
        }
        match loose.get(next) {
            Some(extra) => Err(format!("unexpected argument {}", shown(extra))),
            None => Ok(()),
        }
    }

    /// The usage text, wrapped to `width` columns (spec chapter 27, "The
    /// help text").
    pub fn help(&self, width: usize) -> String {
        let mut text = String::new();
        if !self.description.is_empty() {
            for line in wrap(&self.description, width) {
                text.push_str(&line);
                text.push('\n');
            }
            text.push('\n');
        }
        text.push_str(&format!("Usage: {} [options]", self.name));
        let mut arguments = Vec::new();
        for item in &self.items {
            let (usage, row) = match &item.kind {
                Kind::Positional { required: true } => {
                    (format!(" <{}>", item.name), format!("<{}>", item.name))
                }
                Kind::Positional { required: false } => {
                    (format!(" [{}]", item.name), format!("<{}>", item.name))
                }
                Kind::Variadic => (
                    format!(" [{}...]", item.name),
                    format!("<{}...>", item.name),
                ),
                _ => continue,
            };
            text.push_str(&usage);
            arguments.push((row, item.description.clone()));
        }
        text.push('\n');
        let mut options = Vec::new();
        for item in &self.items {
            let (value, extra) = match &item.kind {
                Kind::Flag => ("", String::new()),
                Kind::Option { default, .. } => (
                    " <value>",
                    default
                        .as_ref()
                        .map_or(String::new(), |d| format!("(default: {d})")),
                ),
                _ => continue,
            };
            let short = item.short.map_or("    ".to_string(), |c| format!("-{c}, "));
            let description = [item.description.clone(), extra]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            options.push((format!("{short}--{}{value}", item.name), description));
        }
        options.push(("-h, --help".into(), "Show this help".into()));
        if self.version.is_some() {
            options.push(("    --version".into(), "Show the version".into()));
        }
        let left = arguments
            .iter()
            .chain(&options)
            .map(|(left, _)| left.chars().count())
            .max()
            .unwrap_or(0);
        for (title, rows) in [("Arguments:", &arguments), ("Options:", &options)] {
            if rows.is_empty() {
                continue;
            }
            text.push_str(&format!("\n{title}\n"));
            for (left_text, description) in rows {
                text.push_str(&row(left_text, description, left, width));
            }
        }
        text
    }
}

fn is_number(argument: &str) -> bool {
    let rest = argument.trim_start_matches('-');
    rest.chars().next().is_some_and(|c| c.is_ascii_digit())
        || (rest.starts_with('.') && rest[1..].starts_with(|c: char| c.is_ascii_digit()))
}

/// One row: two spaces, the left column padded to `left`, two spaces, and
/// the description wrapped in the space that is left, at least 20 columns.
fn row(left_text: &str, description: &str, left: usize, width: usize) -> String {
    let indent = 2 + left + 2;
    let mut line = format!("  {left_text}");
    if description.is_empty() {
        return line + "\n";
    }
    let pad = left - left_text.chars().count() + 2;
    line.push_str(&" ".repeat(pad));
    let room = width.saturating_sub(indent).max(20);
    let mut out = String::new();
    for (position, piece) in wrap(description, room).iter().enumerate() {
        if position == 0 {
            out.push_str(&line);
        } else {
            out.push_str(&" ".repeat(indent));
        }
        out.push_str(piece);
        out.push('\n');
    }
    out
}

/// Greedy wrapping at spaces: a word is never split, so a word longer than
/// `width` has a line of its own.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(last) if last.chars().count() + 1 + word.chars().count() <= width => {
                last.push(' ');
                last.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

#[cfg(test)]
mod tests;
