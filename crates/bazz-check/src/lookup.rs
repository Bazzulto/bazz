//! Name lookup: from a name and the place it is used, to its symbol,
//! following the lookup order of spec chapter 11, "How a name is found".
//!
//! Entry points: `Walker::find` (a bare name), `Walker::qualified` (a name
//! after a namespace, such as `Geo.Square`), `Walker::lower` (a written
//! type, to a `TypeId`), and the reports for what lookup can go wrong:
//! E0010 not defined, E0021 not visible, E0022 ambiguous.
//!
//! The order, which stops at the first match:
//!
//! 1. local variables and parameters, innermost scope first;
//! 2. members of the current class, its bases and its interfaces;
//! 3. top-level variables of `main.bazz`, from its functions and classes;
//! 4. the file's own namespace;
//! 5. the global namespace, which every file sees without an import;
//! 6. imports, of the file and of the enclosing blocks;
//! 7. the library namespace `Bazzulto`, which every file imports without
//!    writing it. Everything else comes earlier, so a declaration of your
//!    own called `Console` hides the library's.
//!
//! In a type position (`var c: Circle`) only types count, so steps 2 and 3
//! are skipped and a local variable never hides a class.

use bazz_syntax::ast::{self, TypeKind};
use bazz_syntax::diagnostic::Diagnostic;
use bazz_syntax::span::Span;

use crate::imports::{ImportId, Target};
use crate::resolve::Walker;
use crate::symbols::{NamespaceId, SymbolId, SymbolKind, Visibility};
use crate::types::{Type, TypeId};

/// What kind of name is wanted where it is used.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Want {
    Value,
    Type,
}

/// The outcome of a lookup.
pub(crate) enum Found {
    Symbol(SymbolId),
    /// It exists, but this code may not see it (E0021).
    Hidden(SymbolId),
    /// Two imports bring in different symbols with this name (E0022).
    Ambiguous(Vec<SymbolId>),
    Missing,
}

impl Walker<'_> {
    /// Looks up a bare name, in the order of spec chapter 11.
    pub(crate) fn find(&mut self, name: &str, want: Want) -> Found {
        // 1. Locals, parameters and type parameters.
        for scope in self.scopes.iter().rev() {
            if let Some(&symbol) = scope.names.get(name) {
                if self.fits(symbol, want) {
                    return Found::Symbol(symbol);
                }
            }
        }
        if want == Want::Value {
            // 2. Members of the current class, inherited ones included.
            if let Some(class) = self.class {
                if let Some(member) = self.context.program.find_member(class, name) {
                    return match self.visible(member) {
                        true => Found::Symbol(member),
                        false => Found::Hidden(member),
                    };
                }
            }
            // 3. The script's variables, seen from its declarations.
            if self.sees_script_variables {
                if let Some(&symbol) = self.context.script_variables.get(name) {
                    return Found::Symbol(symbol);
                }
            }
        }
        // 4. The file's own namespace, so an import never changes the
        // meaning of a name the namespace already defines.
        let own = self.context.program.namespace(self.namespace);
        if let Some(&symbol) = own.declarations.get(name) {
            if self.fits(symbol, want) {
                return Found::Symbol(symbol);
            }
        }
        // 5. The global namespace. From another namespace only its public
        // declarations are visible; an internal one is remembered: if
        // nothing else matches, "not visible" is the better error.
        let mut hidden = None;
        if let Some(&global) = self.context.namespaces_by_name.get("") {
            let declarations = &self.context.program.namespace(global).declarations;
            if let Some(&symbol) = declarations.get(name) {
                if self.fits(symbol, want) {
                    match self.visible(symbol) {
                        true => return Found::Symbol(symbol),
                        false => hidden = Some(Found::Hidden(symbol)),
                    }
                }
            }
        }
        // 6. Imports, which remember a hidden name the same way.
        let imported = self.imported(name, want);
        if !matches!(imported, Found::Missing | Found::Hidden(_)) {
            return imported;
        }
        // 7. The library namespace `Bazzulto`, imported implicitly. Its
        // types are values too, for their static members: `Int.Parse`.
        // The classes the library declares in files of its own, such as
        // `Math`, are declarations of that namespace like yours.
        let program = &self.context.program;
        let library = program.library.get(name).copied().or_else(|| {
            let declared = program
                .namespace(program.library_namespace)
                .declarations
                .get(name);
            declared.copied().filter(|&symbol| self.fits(symbol, want))
        });
        match library {
            Some(symbol) => Found::Symbol(symbol),
            None => hidden.unwrap_or(imported),
        }
    }

    /// Whether `symbol` is the kind of thing wanted here. A class is a value
    /// too: `Shape.Largest(...)` calls a static function through it.
    fn fits(&self, symbol: SymbolId, want: Want) -> bool {
        let kind = &self.context.program.symbol(symbol).kind;
        match want {
            Want::Type => matches!(
                kind,
                SymbolKind::Class(_)
                    | SymbolKind::Interface(_)
                    | SymbolKind::Enum(_)
                    | SymbolKind::TypeParameter
                    | SymbolKind::BuiltinType
            ),
            Want::Value => !matches!(kind, SymbolKind::TypeParameter),
        }
    }

    /// The imports visible here: the file's, then those of the blocks
    /// around this place, each from its own line on.
    fn visible_imports(&self) -> Vec<ImportId> {
        let mut imports = self.context.file_imports[self.file].clone();
        for scope in &self.scopes {
            imports.extend(&scope.imports);
        }
        imports
    }

    /// Step 5: the name, brought in by imports. Every import that has it
    /// counts as used, even when the use turns out ambiguous or not
    /// visible: that use is reported already, and "never used" would be
    /// one complaint too many.
    fn imported(&mut self, name: &str, want: Want) -> Found {
        let mut found: Vec<(SymbolId, ImportId)> = Vec::new();
        let mut hidden = None;
        let mut hidden_by = Vec::new();
        for id in self.visible_imports() {
            match &self.context.imports[id].target {
                Target::Whole(namespace) => {
                    let declarations = &self.context.program.namespace(*namespace).declarations;
                    let Some(&symbol) = declarations.get(name) else {
                        continue;
                    };
                    if !self.fits(symbol, want) {
                        continue;
                    }
                    match self.visible(symbol) {
                        true => found.push((symbol, id)),
                        false => {
                            hidden = Some(symbol);
                            hidden_by.push(id);
                        }
                    }
                }
                Target::Names(names) => {
                    for &(ref used_as, symbol) in names {
                        if used_as == name && self.fits(symbol, want) {
                            found.push((symbol, id));
                        }
                    }
                }
                Target::Alias { .. } | Target::Broken => {}
            }
        }
        for id in found.iter().map(|&(_, id)| id).chain(hidden_by) {
            self.context.imports[id].used = true;
        }
        let mut symbols: Vec<SymbolId> = found.iter().map(|&(symbol, _)| symbol).collect();
        symbols.sort();
        symbols.dedup();
        match symbols.as_slice() {
            [] => hidden.map_or(Found::Missing, Found::Hidden),
            [symbol] => Found::Symbol(*symbol),
            _ => Found::Ambiguous(symbols),
        }
    }

    /// May code here see `symbol`? (spec chapter 11, "Visibility".)
    pub(crate) fn visible(&self, symbol: SymbolId) -> bool {
        let program = &self.context.program;
        let target = program.symbol(symbol);
        program.is_visible(target.visibility, target.parent, self.class, self.namespace)
    }

    /// A name after a namespace: `Geo.Square`, `Net.Stream`, or
    /// `MyApp.Net.Stream`. A namespace can be named by an alias (`Geo`),
    /// by the last part of a whole import (`Net`), or in full.
    ///
    /// Returns `None` when no import names a namespace at the start of
    /// `names`. Otherwise it resolves the name after the namespace, or
    /// reports why it cannot, and returns where that name is in `names`.
    pub(crate) fn qualified(&mut self, names: &[Span], want: Want) -> Option<usize> {
        let texts: Vec<&str> = names.iter().map(|&span| self.text(span)).collect();
        let mut matches: Vec<(usize, NamespaceId, ImportId)> = Vec::new();
        for id in self.visible_imports() {
            let (namespace, qualifiers) = match &self.context.imports[id].target {
                Target::Whole(namespace) => {
                    let full: Vec<String> = self
                        .context
                        .program
                        .namespace(*namespace)
                        .name
                        .split('.')
                        .map(String::from)
                        .collect();
                    let last = vec![full[full.len() - 1].clone()];
                    (*namespace, vec![last, full])
                }
                Target::Alias { namespace, name } => (*namespace, vec![vec![name.clone()]]),
                Target::Names(_) | Target::Broken => continue,
            };
            for qualifier in qualifiers {
                let length = qualifier.len();
                if length < texts.len() && texts[..length] == qualifier[..] {
                    matches.push((length, namespace, id));
                }
            }
        }
        if matches.is_empty() && texts.len() > 1 && texts[0] == "Bazzulto" {
            return Some(self.library_qualified(names, &texts, want));
        }
        // The longest qualifier wins: `MyApp.Net.Stream` is the `Stream`
        // of `MyApp.Net` even if a namespace is also called `MyApp`.
        let length = matches.iter().map(|&(length, _, _)| length).max()?;
        let best: Vec<_> = matches
            .into_iter()
            .filter(|&(found, _, _)| found == length)
            .collect();
        let namespace = best[0].1;
        for &(_, _, id) in &best {
            self.context.imports[id].used = true;
        }
        let qualifier = names[length - 1];
        if best.iter().any(|&(_, other, _)| other != namespace) {
            let namespaces: Vec<SymbolId> = best
                .iter()
                .map(|&(_, other, _)| self.context.program.namespace(other).symbol)
                .collect();
            self.ambiguous(qualifier, &namespaces);
            return Some(length);
        }
        self.record(qualifier, self.context.program.namespace(namespace).symbol);
        let name = names[length];
        let declarations = &self.context.program.namespace(namespace).declarations;
        match declarations
            .get(texts[length])
            .copied()
            .filter(|&symbol| self.fits(symbol, want))
        {
            Some(symbol) if self.visible(symbol) => self.record(name, symbol),
            Some(symbol) => self.hidden(symbol, name),
            None => self.not_in_namespace(namespace, name),
        }
        Some(length)
    }

    /// `Bazzulto.Console`: a name of the library, named through its
    /// namespace. It reaches the library's declaration even where one of
    /// your own has the same name (spec chapter 11). Returns where the name
    /// after `Bazzulto` is in `names`.
    fn library_qualified(&mut self, names: &[Span], texts: &[&str], want: Want) -> usize {
        let namespace = self.context.program.library_namespace;
        self.record(names[0], self.context.program.namespace(namespace).symbol);
        let found = self
            .context
            .program
            .namespace(namespace)
            .declarations
            .get(texts[1])
            .copied()
            .filter(|&symbol| self.fits(symbol, want));
        match found {
            Some(symbol) => self.record(names[1], symbol),
            None => self.not_in_namespace(namespace, names[1]),
        }
        1
    }

    /// Reports a lookup that did not find a visible symbol.
    pub(crate) fn report_not_found(&mut self, found: Found, name: Span, want: Want) {
        match found {
            Found::Symbol(symbol) => self.record(name, symbol),
            Found::Hidden(symbol) => self.hidden(symbol, name),
            Found::Ambiguous(symbols) => self.ambiguous(name, &symbols),
            Found::Missing => {
                let text = self.text(name);
                let (label, help) = match want {
                    Want::Value => (
                        "no variable, function or class has this name here".to_string(),
                        format!("check the spelling, or declare it before this line: `var {text} = ...`"),
                    ),
                    Want::Type => (
                        "no class, interface or type has this name here".to_string(),
                        "check the spelling, or import the namespace that declares it".to_string(),
                    ),
                };
                self.report(
                    Diagnostic::error("E0010", format!("`{text}` is not defined"), name, label)
                        .with_help(help),
                );
            }
        }
    }

    /// E0010 for a name after a namespace qualifier.
    pub(crate) fn not_in_namespace(&mut self, namespace: NamespaceId, name: Span) {
        let text = self.text(name);
        let namespace = self.context.program.namespace_name(namespace).to_string();
        self.report(
            Diagnostic::error(
                "E0010",
                format!("`{text}` is not defined in {namespace}"),
                name,
                format!("{namespace} has no declaration with this name"),
            )
            .with_help("check the spelling, and the namespace it comes from"),
        );
    }

    /// E0021: `symbol` exists, but the code at `name` may not see it. The
    /// message says why, in the words of spec chapter 11.
    pub(crate) fn hidden(&mut self, symbol: SymbolId, name: Span) {
        let program = &self.context.program;
        let target = program.symbol(symbol);
        let text = target.name.clone();
        let owner = target
            .parent
            .map(|parent| program.symbol(parent).name.clone())
            .unwrap_or_default();
        let namespace = program
            .namespace_of(symbol)
            .map(|id| program.namespace_name(id).to_string())
            .unwrap_or_default();
        let (message, label, help) = match target.visibility {
            Visibility::Private => (
                format!("`{text}` is private to {owner}"),
                format!("only {owner} itself can use it"),
                format!("make it `protected` in {owner} to share it with derived classes, or `public` to share it with everyone"),
            ),
            Visibility::Protected => (
                format!("`{text}` is protected in {owner}"),
                format!("only {owner} and the classes derived from it can use it"),
                format!("use it from a class derived from {owner}, or make it `public` there"),
            ),
            _ => (
                format!("`{text}` is internal to {namespace}"),
                format!("only code in {namespace} can use it"),
                format!("make it `public` in {namespace} to share it with other namespaces"),
            ),
        };
        self.report(Diagnostic::error("E0021", message, name, label).with_help(help));
    }

    /// E0022: the name at `name` could be any of `symbols`, each from
    /// another namespace.
    pub(crate) fn ambiguous(&mut self, name: Span, symbols: &[SymbolId]) {
        let text = self.text(name);
        let program = &self.context.program;
        let mut namespaces: Vec<String> = symbols
            .iter()
            .filter_map(|&symbol| program.namespace_of(symbol))
            .map(|id| program.namespace_name(id).to_string())
            .collect();
        namespaces.sort();
        namespaces.dedup();
        let label = match namespaces.as_slice() {
            [first, second] => format!("{first} and {second} both have `{text}`"),
            [rest @ .., last] => format!("{} and {last} all have `{text}`", rest.join(", ")),
            [] => format!("several imports bring in `{text}`"),
        };
        let short = |namespace: &str| {
            namespace
                .rsplit('.')
                .next()
                .unwrap_or(namespace)
                .to_string()
        };
        let help = match namespaces.as_slice() {
            [first, .., last] => format!(
                "qualify it, such as `{}.{text}`, or import one under another name: `import {last}.{text} as {}{text}`",
                short(first),
                short(last)
            ),
            _ => "qualify it with its namespace".to_string(),
        };
        self.report(
            Diagnostic::error("E0022", format!("`{text}` is ambiguous"), name, label)
                .with_help(help),
        );
    }

    /// The type a written type stands for. Every name in it is resolved,
    /// and the result is stored in `Program::written_types` under the
    /// type's span, for phase C.
    ///
    /// One rule of the spec is applied here, once for every type: a
    /// generic type needs exactly as many type arguments as it has
    /// parameters (E0044). A type means what it says: `(Int, Error)` is a
    /// tuple whose Error is never null, as for any class.
    pub(crate) fn lower(&mut self, ty: &ast::Type) -> TypeId {
        let id = match &ty.kind {
            TypeKind::Named { path, arguments } => {
                let arguments: Vec<TypeId> = arguments
                    .iter()
                    .map(|argument| self.lower(argument))
                    .collect();
                let lowered = match self.type_name(path) {
                    Some(symbol) => self.named_type(symbol, arguments, ty.span),
                    None => Type::Unknown,
                };
                self.context.program.types.intern(lowered)
            }
            TypeKind::Nullable(inner) => {
                let inner = self.lower(inner);
                self.context.program.types.nullable(inner)
            }
            TypeKind::Tuple(elements) => {
                let elements = elements.iter().map(|element| self.lower(element)).collect();
                self.context.program.types.intern(Type::Tuple(elements))
            }
            TypeKind::Function {
                parameters,
                result,
                throws,
            } => {
                let parameters = parameters
                    .iter()
                    .map(|parameter| self.lower(parameter))
                    .collect();
                let result = self.lower(result);
                let types = &mut self.context.program.types;
                types.intern(Type::Function {
                    parameters,
                    result,
                    throws: *throws,
                })
            }
            TypeKind::Error => self.context.program.types.intern(Type::Unknown),
        };
        self.context
            .program
            .written_types
            .insert((self.file, ty.span), id);
        id
    }

    /// The symbol a type name stands for, reported when there is none.
    fn type_name(&mut self, path: &ast::Path) -> Option<SymbolId> {
        let first = path.segments[0];
        if path.segments.len() == 1 {
            return match self.find(self.text(first), Want::Type) {
                Found::Symbol(symbol) => {
                    self.record(first, symbol);
                    Some(symbol)
                }
                found => {
                    self.report_not_found(found, first, Want::Type);
                    None
                }
            };
        }
        let Some(at) = self.qualified(&path.segments, Want::Type) else {
            self.report_not_found(Found::Missing, first, Want::Type);
            return None;
        };
        // A type name ends at the declaration: classes hold no types.
        if let Some(&extra) = path.segments.get(at + 1) {
            self.report_not_found(Found::Missing, extra, Want::Type);
            return None;
        }
        self.symbol_at(path.segments[at])
    }

    /// The type a resolved type name stands for, with its arguments.
    fn named_type(&mut self, symbol: SymbolId, mut arguments: Vec<TypeId>, span: Span) -> Type {
        let program = &self.context.program;
        let target = program.symbol(symbol);
        let parameters: Vec<String> = match &target.kind {
            SymbolKind::Class(info) | SymbolKind::Interface(info) => info
                .type_parameters
                .iter()
                .map(|&id| program.symbol(id).name.clone())
                .collect(),
            SymbolKind::BuiltinType if target.name == "List" => vec!["T".to_string()],
            _ => Vec::new(),
        };
        if arguments.len() != parameters.len() {
            self.type_argument_count(symbol, &parameters, arguments.len(), span);
            let unknown = self.context.program.types.intern(Type::Unknown);
            arguments.resize(parameters.len(), unknown);
        }
        let target = self.context.program.symbol(symbol);
        match (&target.kind, target.name.as_str()) {
            (SymbolKind::Class(_), _) => Type::Class { symbol, arguments },
            (SymbolKind::Interface(_), _) => Type::Interface { symbol, arguments },
            (SymbolKind::Enum(_), _) => Type::Enum(symbol),
            (SymbolKind::TypeParameter, _) => Type::Parameter(symbol),
            (SymbolKind::BuiltinType, "List") => Type::List(arguments[0]),
            // `Console` and `Debug` hold only static members.
            (SymbolKind::BuiltinType, name) => {
                crate::typecheck::library_type(name).unwrap_or(Type::Class { symbol, arguments })
            }
            _ => Type::Unknown,
        }
    }

    /// E0044: `List<Int, Int>`, or `Box` without its `<T>`.
    fn type_argument_count(
        &mut self,
        symbol: SymbolId,
        parameters: &[String],
        written: usize,
        span: Span,
    ) {
        let name = self.context.program.symbol(symbol).name.clone();
        let wanted = parameters.len();
        let (message, help) = match wanted {
            0 => (
                format!("`{name}` takes no type arguments"),
                format!("write just `{name}`"),
            ),
            _ => (
                format!(
                    "`{name}` takes {wanted} type argument{}, and {written} {} written here",
                    plural(wanted),
                    if written == 1 { "is" } else { "are" }
                ),
                format!(
                    "write one type for each parameter: `{name}<{}>`",
                    parameters.join(", ")
                ),
            ),
        };
        let label = format!("this has {written} type argument{}", plural(written));
        self.report(Diagnostic::error("E0044", message, span, label).with_help(help));
    }
}

/// "s" after a count other than one: "1 argument", "2 arguments".
pub(crate) fn plural(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

#[cfg(test)]
mod tests;
