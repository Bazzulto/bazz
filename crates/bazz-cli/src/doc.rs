//! `bazz doc`: turns `///` doc comments into Markdown pages, for the
//! library and for your programs alike.
//!
//! Entry points: `run`, the subcommand; `pages`, which makes the pages of
//! a set of parsed files; and `check_examples`, which compiles every
//! ` ```bazz ` example of their doc comments (`bazz doc --check`).
//!
//! # What it writes
//!
//! The pages are made for the content collections of Astro Starlight, the
//! site generator of the Bazz website, and the layout is a contract the
//! site relies on:
//!
//! - one page per type, `<out>/<namespace>/<type>.md`, both lowercase,
//!   with the namespace's dots as folders: `bazzulto/string.md`,
//!   `bazzulto/collections/dictionary.md`. A type of the global namespace
//!   (`main.bazz`) is at `<out>/<type>.md`;
//! - one `index.md` per namespace, next to its types, listing them by
//!   kind (Errors, Classes, Structs, Interfaces, Enums) with their summaries, and the functions and constants of the namespace;
//! - each page starts with YAML frontmatter: `title`, `description` (the
//!   first sentence of the summary) and `sidebar.label`;
//! - code blocks are fenced as ` ```bazz `, and a type named on a page
//!   links to its page with a relative Markdown link, `./list.md`.
//!
//! The output is deterministic: types are sorted by name, members keep the
//! order of their file, and nothing depends on the time or the machine.
//! So the pages can be committed, compared and snapshot-tested.
//!
//! # What is documented
//!
//! Everything that code outside its file can use: every declaration
//! except the private ones. Class members are private unless they say
//! otherwise (spec chapter 11), so only the members marked `public`,
//! `protected` or `internal` get a section.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use bazz_check::{check, SourceFile, MAIN};
use bazz_syntax::ast::{self, Doc, Item, Member, Visibility, VisibilityKind};
use bazz_syntax::diagnostic::Severity;
use bazz_syntax::parser::parse;

/// One file to document: its path, its text and its tree.
pub struct Documented<'a> {
    pub path: &'a str,
    pub source: &'a str,
    pub file: &'a ast::File,
}

/// `bazz doc [--check] (--library | <program>) [--out <dir>]`.
pub fn run(arguments: &[&str]) -> ExitCode {
    let mut out = None;
    let (mut library, mut check_only) = (false, false);
    let mut program = Vec::new();
    let mut rest = arguments.iter();
    while let Some(&argument) = rest.next() {
        match argument {
            "--library" => library = true,
            "--check" => check_only = true,
            "--out" => match rest.next() {
                Some(&dir) => out = Some(dir),
                None => return usage(),
            },
            _ => program.push(argument),
        }
    }
    if library == !program.is_empty() || (out.is_none() && !check_only) {
        return usage();
    }
    let owned: Vec<(String, String, ast::File)> = if library {
        Vec::new()
    } else {
        match read_and_parse(&program) {
            Ok(files) => files,
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::FAILURE;
            }
        }
    };
    let files: Vec<Documented> = if library {
        bazz_check::library::all_files()
            .map(|file| Documented {
                path: file.path,
                source: file.source,
                file: &file.file,
            })
            .collect()
    } else {
        owned
            .iter()
            .map(|(path, source, file)| Documented { path, source, file })
            .collect()
    };
    let failures = check_examples(&files, if library { &[] } else { &owned });
    for failure in &failures {
        eprintln!("{failure}");
    }
    if !failures.is_empty() {
        eprintln!("bazz doc: {} example(s) do not compile", failures.len());
        return ExitCode::FAILURE;
    }
    if check_only {
        return ExitCode::SUCCESS;
    }
    let out = Path::new(out.expect("checked above"));
    for (path, text) in pages(&files) {
        let target = out.join(&path);
        let written = target
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|_| fs::write(&target, text));
        if let Err(error) = written {
            eprintln!("bazz: cannot write {}: {error}", target.display());
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("usage: bazz doc (--library | <program>) --out <dir>\n       bazz doc --check (--library | <program>)");
    ExitCode::from(2)
}

/// Reads and parses the files of a program; a mistake the parser finds is
/// printed, since a page of code that does not parse would be wrong.
fn read_and_parse(program: &[&str]) -> Result<Vec<(String, String, ast::File)>, String> {
    let (files, names) = crate::read_program(program)?;
    let mut parsed = Vec::new();
    for (file, name) in files.into_iter().zip(names) {
        let (tree, diagnostics) = parse(&file.source);
        let errors: Vec<String> = diagnostics
            .iter()
            .filter(|found| found.severity == Severity::Error)
            .map(|found| found.render(&name, &file.source))
            .collect();
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        parsed.push((file.path, file.source, tree));
    }
    Ok(parsed)
}

// ----- Examples -----

/// Compiles every ` ```bazz ` example of the doc comments, and gives one
/// message per example that does not. An example runs as `main.bazz`; in a
/// program, next to the program's other files (`program`), so it can
/// import its namespaces. Why compile them? An example that no longer
/// compiles teaches something false, and nobody notices until a reader
/// copies it.
pub fn check_examples(
    files: &[Documented],
    program: &[(String, String, ast::File)],
) -> Vec<String> {
    let mut failures = Vec::new();
    for documented in files {
        for (owner, doc) in docs_of(documented) {
            for example in [&doc.example, &doc.remarks]
                .into_iter()
                .flatten()
                .flat_map(|text| code_blocks(text))
            {
                let mut sources: Vec<SourceFile> = program
                    .iter()
                    .filter(|(path, _, _)| path != MAIN)
                    .map(|(path, source, _)| SourceFile {
                        path: path.clone(),
                        source: source.clone(),
                    })
                    .collect();
                sources.push(SourceFile {
                    path: MAIN.to_string(),
                    source: example.clone(),
                });
                let result = check(&sources);
                if result.has_errors() {
                    let errors: Vec<String> = result
                        .diagnostics
                        .iter()
                        .filter(|found| found.diagnostic.severity == Severity::Error)
                        .map(|found| {
                            let file = &result.files[found.file];
                            let name = if file.path == MAIN {
                                "example"
                            } else {
                                &file.path
                            };
                            found.diagnostic.render(name, &file.source)
                        })
                        .collect();
                    failures.push(format!(
                        "the example of {owner} in {} does not compile:\n{}",
                        documented.path,
                        errors.join("\n")
                    ));
                }
            }
        }
    }
    failures
}

/// The code of every ` ```bazz ` block in a Markdown text.
fn code_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        match &mut current {
            None if trimmed.starts_with("```bazz") => current = Some(String::new()),
            Some(code) if trimmed.starts_with("```") => {
                blocks.push(std::mem::take(code));
                current = None;
            }
            Some(code) => {
                code.push_str(line);
                code.push('\n');
            }
            None => {}
        }
    }
    blocks
}

/// Every doc comment of a file, with the name of what it documents.
fn docs_of<'a>(documented: &Documented<'a>) -> Vec<(String, &'a Doc)> {
    let source = documented.source;
    let mut docs = Vec::new();
    let mut add = |owner: String, doc: &'a Option<Doc>| {
        if let Some(doc) = doc {
            docs.push((owner, doc));
        }
    };
    for item in &documented.file.items {
        match item {
            Item::Class(class) => {
                let name = class.name.text(source);
                add(name.to_string(), &class.doc);
                for member in &class.members {
                    let (member_name, doc) = member_name_and_doc(member, source);
                    add(format!("{name}.{member_name}"), doc);
                }
            }
            Item::Interface(interface) => {
                let name = interface.name.text(source);
                add(name.to_string(), &interface.doc);
                for method in &interface.methods {
                    add(format!("{name}.{}", method.name.text(source)), &method.doc);
                }
                for property in &interface.properties {
                    add(
                        format!("{name}.{}", property.name.text(source)),
                        &property.doc,
                    );
                }
            }
            Item::Enum(enumeration) => {
                let name = enumeration.name.text(source);
                add(name.to_string(), &enumeration.doc);
                for value in &enumeration.values {
                    add(format!("{name}.{}", value.name.text(source)), &value.doc);
                }
                for method in &enumeration.methods {
                    add(format!("{name}.{}", method.name.text(source)), &method.doc);
                }
            }
            Item::Function(function) => add(function.name.text(source).to_string(), &function.doc),
            Item::Statement(ast::Statement {
                kind: ast::StatementKind::Const(constant),
                ..
            }) => add(constant.name.text(source).to_string(), &constant.doc),
            Item::Statement(_) => {}
        }
    }
    docs
}

fn member_name_and_doc<'a>(member: &'a Member, source: &'a str) -> (&'a str, &'a Option<Doc>) {
    match member {
        Member::Method(function) => (function.name.text(source), &function.doc),
        Member::Property(property) => (property.name.text(source), &property.doc),
        Member::Constructor(constructor) => ("new", &constructor.doc),
        Member::Field(field) => (field.name.text(source), &field.doc),
        Member::Const(constant) => (constant.name.text(source), &constant.doc),
        Member::Indexer(indexer) => ("this", &indexer.doc),
    }
}

// ----- Pages -----

/// A type to document, and where its page goes.
struct TypePage<'a> {
    namespace: String,
    name: &'a str,
    source: &'a str,
    item: &'a Item,
}

impl TypePage<'_> {
    fn path(&self) -> String {
        format!("{}{}.md", folder(&self.namespace), self.name.to_lowercase())
    }

    fn doc(&self) -> Option<&Doc> {
        match self.item {
            Item::Class(class) => class.doc.as_ref(),
            Item::Interface(interface) => interface.doc.as_ref(),
            Item::Enum(enumeration) => enumeration.doc.as_ref(),
            _ => None,
        }
    }
}

/// The folder of a namespace's pages, with its `/`: `bazzulto/`, or
/// nothing for the global namespace.
fn folder(namespace: &str) -> String {
    if namespace.is_empty() {
        return String::new();
    }
    format!("{}/", namespace.to_lowercase().replace('.', "/"))
}

/// Every page of a set of files: its path under the output folder, and its
/// text. Sorted by path, so the order never changes.
pub fn pages(files: &[Documented]) -> BTreeMap<String, String> {
    let mut types: Vec<TypePage> = Vec::new();
    let mut namespaces: BTreeMap<String, Vec<(&str, &Item)>> = BTreeMap::new();
    for documented in files {
        let namespace = documented
            .file
            .namespace
            .as_ref()
            .map_or(String::new(), |path| {
                path.span.text(documented.source).to_string()
            });
        let entry = namespaces.entry(namespace.clone()).or_default();
        for item in &documented.file.items {
            let name = match item {
                Item::Class(class) if !is_private(&class.visibility) => class.name,
                Item::Interface(interface) if !is_private(&interface.visibility) => interface.name,
                Item::Enum(enumeration) if !is_private(&enumeration.visibility) => enumeration.name,
                Item::Function(_) | Item::Statement(_) => {
                    entry.push((documented.source, item));
                    continue;
                }
                _ => continue,
            };
            types.push(TypePage {
                namespace: namespace.clone(),
                name: name.text(documented.source),
                source: documented.source,
                item,
            });
        }
    }
    types.sort_by(|a, b| (&a.namespace, a.name).cmp(&(&b.namespace, b.name)));
    let linker = Linker {
        pages: types
            .iter()
            .map(|page| (page.name.to_string(), page.path()))
            .collect(),
    };
    let mut pages = BTreeMap::new();
    for page in &types {
        pages.insert(page.path(), type_page(page, &linker));
    }
    for (namespace, others) in &namespaces {
        let listed: Vec<&TypePage> = types
            .iter()
            .filter(|page| &page.namespace == namespace)
            .collect();
        let path = format!("{}index.md", folder(namespace));
        pages.insert(
            path.clone(),
            index_page(namespace, &listed, others, &path, &linker),
        );
    }
    pages
}

fn is_private(visibility: &Option<Visibility>) -> bool {
    matches!(
        visibility,
        Some(Visibility {
            kind: VisibilityKind::Private,
            ..
        })
    )
}

/// A class member is private unless it says otherwise.
fn is_shown_member(visibility: &Option<Visibility>) -> bool {
    visibility.is_some() && !is_private(visibility)
}

/// Finds the page of a type by its name, and writes relative links to it.
struct Linker {
    pages: BTreeMap<String, String>,
}

impl Linker {
    /// A link from the page at `from` to the page of `name`, if it has one.
    fn link(&self, name: &str, from: &str) -> Option<String> {
        let target = self.pages.get(name)?;
        Some(format!("[{name}]({})", relative(from, target)))
    }

    /// A type as written in a signature, with each name that has a page
    /// linked to it, and `<` and `>` escaped so Markdown keeps them.
    fn ty(&self, written: &ast::Type, source: &str, from: &str) -> String {
        match &written.kind {
            ast::TypeKind::Named { path, arguments } => {
                let name = path.span.text(source);
                let mut text = self.link(name, from).unwrap_or_else(|| name.to_string());
                if !arguments.is_empty() {
                    let arguments: Vec<String> = arguments
                        .iter()
                        .map(|argument| self.ty(argument, source, from))
                        .collect();
                    text.push_str(&format!("&lt;{}&gt;", arguments.join(", ")));
                }
                text
            }
            ast::TypeKind::Nullable(inner) => format!("{}?", self.ty(inner, source, from)),
            ast::TypeKind::Tuple(items) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|item| self.ty(item, source, from))
                    .collect();
                format!("({})", items.join(", "))
            }
            ast::TypeKind::Function {
                parameters,
                result,
                throws,
            } => {
                let parameters: Vec<String> = parameters
                    .iter()
                    .map(|parameter| self.ty(parameter, source, from))
                    .collect();
                let throws = if *throws { " throws" } else { "" };
                format!(
                    "({}){throws} =&gt; {}",
                    parameters.join(", "),
                    self.ty(result, source, from)
                )
            }
            ast::TypeKind::Error => String::new(),
        }
    }
}

/// The relative path from the page `from` to the page `to`, both relative
/// to the output folder: `./list.md`, `../bazzulto/string.md`.
fn relative(from: &str, to: &str) -> String {
    let from: Vec<&str> = from.split('/').collect();
    let to: Vec<&str> = to.split('/').collect();
    let (from_folders, to_folders) = (&from[..from.len() - 1], &to[..to.len() - 1]);
    let shared = from_folders
        .iter()
        .zip(to_folders)
        .take_while(|(a, b)| a == b)
        .count();
    let mut parts: Vec<&str> = vec![".."; from_folders.len() - shared];
    parts.extend(&to[shared..]);
    let path = parts.join("/");
    if path.starts_with("..") {
        path
    } else {
        format!("./{path}")
    }
}

/// The YAML frontmatter Starlight reads.
fn frontmatter(title: &str, description: &str) -> String {
    format!(
        "---\ntitle: {}\ndescription: {}\nsidebar:\n  label: {}\n---\n\n",
        yaml(title),
        yaml(description),
        yaml(title)
    )
}

/// A YAML string in double quotes, so a `:` or a `#` in it means nothing.
fn yaml(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The first sentence of a summary, on one line and without code marks,
/// for the description of a page.
fn first_sentence(summary: &str) -> String {
    let text = one_line(summary).replace('`', "");
    match text.find(". ") {
        Some(end) => text[..=end].to_string(),
        None => text,
    }
}

/// A text on one line: a table cell or a list item cannot hold a break.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn type_page(page: &TypePage, linker: &Linker) -> String {
    let path = page.path();
    let source = page.source;
    let doc = page.doc();
    let summary = doc.map_or("", |doc| doc.summary.as_str());
    let mut text = frontmatter(page.name, &first_sentence(summary));
    if !summary.is_empty() {
        text.push_str(&format!("{summary}\n\n"));
    }
    text.push_str(&format!(
        "```bazz\n{}\n```\n\n",
        type_declaration(page.item, source)
    ));
    let bases: &[ast::Type] = match page.item {
        Item::Class(class) => &class.bases,
        Item::Interface(interface) => &interface.bases,
        _ => &[],
    };
    if !bases.is_empty() {
        let bases: Vec<String> = bases
            .iter()
            .map(|base| linker.ty(base, source, &path))
            .collect();
        text.push_str(&format!("**Bases:** {}\n\n", bases.join(", ")));
    }
    if let Some(doc) = doc {
        doc_sections(&mut text, doc, None, linker, &path, "##");
    }
    let mut sections: Vec<(&str, Vec<String>)> = Vec::new();
    let mut add =
        |title: &'static str, entry: String| match sections.iter_mut().find(|(t, _)| *t == title) {
            Some((_, entries)) => entries.push(entry),
            None => sections.push((title, vec![entry])),
        };
    match page.item {
        Item::Class(class) => {
            for member in &class.members {
                if let Some((title, entry)) = member_entry(member, source, linker, &path) {
                    add(title, entry);
                }
            }
        }
        Item::Interface(interface) => {
            for property in &interface.properties {
                add(
                    "Properties",
                    property_entry(property, source, linker, &path),
                );
            }
            for method in &interface.methods {
                add("Methods", function_entry(method, source, linker, &path));
            }
        }
        Item::Enum(enumeration) => {
            for value in &enumeration.values {
                let name = value.name.text(source);
                let entry = entry(
                    name,
                    value.span.text(source),
                    &value.doc,
                    &[],
                    None,
                    source,
                    linker,
                    &path,
                );
                add("Values", entry);
            }
            for method in enumeration
                .methods
                .iter()
                .filter(|method| !is_private(&method.visibility))
            {
                add("Methods", function_entry(method, source, linker, &path));
            }
        }
        _ => {}
    }
    const ORDER: [&str; 7] = [
        "Values",
        "Constructors",
        "Constants",
        "Fields",
        "Properties",
        "Indexers",
        "Methods",
    ];
    for title in ORDER {
        if let Some((_, entries)) = sections.iter().find(|(t, _)| *t == title) {
            text.push_str(&format!("## {title}\n\n"));
            for entry in entries {
                text.push_str(entry);
            }
        }
    }
    finish(text)
}

/// Ends a page with exactly one line break.
fn finish(text: String) -> String {
    format!("{}\n", text.trim_end())
}

/// The section and the text of a class member, or `None` for a private
/// one.
fn member_entry(
    member: &Member,
    source: &str,
    linker: &Linker,
    from: &str,
) -> Option<(&'static str, String)> {
    Some(match member {
        Member::Method(function) if is_shown_member(&function.visibility) => {
            ("Methods", function_entry(function, source, linker, from))
        }
        Member::Property(property) if is_shown_member(&property.visibility) => {
            ("Properties", property_entry(property, source, linker, from))
        }
        Member::Constructor(constructor) if is_shown_member(&constructor.visibility) => {
            let parameters: Vec<&str> = constructor
                .parameters
                .iter()
                .map(|parameter| parameter.name.text(source))
                .collect();
            let signature = format!(
                "{}new({}){}",
                visibility(&constructor.visibility),
                parameters_text(&constructor.parameters, source),
                if constructor.throws.is_some() {
                    " throws"
                } else {
                    ""
                }
            );
            let heading = format!("new({})", parameters.join(", "));
            (
                "Constructors",
                entry(
                    &heading,
                    &signature,
                    &constructor.doc,
                    &constructor.parameters,
                    None,
                    source,
                    linker,
                    from,
                ),
            )
        }
        Member::Field(field) if is_shown_member(&field.visibility) => {
            let signature = format!(
                "{}{}{}{}: {}",
                visibility(&field.visibility),
                if field.is_static { "static " } else { "" },
                if field.is_readonly { "readonly " } else { "" },
                field.name.text(source),
                field.ty.span.text(source)
            );
            (
                "Fields",
                entry(
                    field.name.text(source),
                    &signature,
                    &field.doc,
                    &[],
                    None,
                    source,
                    linker,
                    from,
                ),
            )
        }
        Member::Const(constant) if is_shown_member(&constant.visibility) => {
            ("Constants", constant_entry(constant, source, linker, from))
        }
        Member::Indexer(indexer) if is_shown_member(&indexer.visibility) => {
            let signature = format!(
                "{}this[{}]: {} {}",
                visibility(&indexer.visibility),
                parameters_text(std::slice::from_ref(&indexer.parameter), source),
                indexer.ty.span.text(source),
                accessors(&indexer.body)
            );
            (
                "Indexers",
                entry(
                    "this[]",
                    &signature,
                    &indexer.doc,
                    std::slice::from_ref(&indexer.parameter),
                    None,
                    source,
                    linker,
                    from,
                ),
            )
        }
        _ => return None,
    })
}

fn visibility(visibility: &Option<Visibility>) -> &'static str {
    match visibility.map(|visibility| visibility.kind) {
        Some(VisibilityKind::Public) => "public ",
        Some(VisibilityKind::Protected) => "protected ",
        Some(VisibilityKind::Internal) => "internal ",
        Some(VisibilityKind::Private) => "private ",
        None => "",
    }
}

fn parameters_text(parameters: &[ast::Parameter], source: &str) -> String {
    parameters
        .iter()
        .map(|parameter| {
            let params = if parameter.params.is_some() {
                "params "
            } else {
                ""
            };
            let ty = parameter
                .ty
                .as_ref()
                .map_or(String::new(), |ty| format!(": {}", ty.span.text(source)));
            format!("{params}{}{ty}", parameter.name.text(source))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `{ get; set; }`, with the accessors the property has; a property
/// computed by `=> ...` reads as `{ get; }`.
fn accessors(body: &ast::PropertyBody) -> String {
    match body {
        ast::PropertyBody::Expression(_) => "{ get; }".to_string(),
        ast::PropertyBody::Accessors { get, set } => {
            let mut parts = Vec::new();
            for (accessor, word) in [(get, "get"), (set, "set")] {
                if let Some(accessor) = accessor {
                    if !is_private(&accessor.visibility) {
                        parts.push(format!("{}{word};", visibility(&accessor.visibility)));
                    }
                }
            }
            format!("{{ {} }}", parts.join(" "))
        }
    }
}

/// The signature of a function, as you would write it, without its body.
fn function_signature(function: &ast::Function, source: &str) -> String {
    let mut text = visibility(&function.visibility).to_string();
    for (on, word) in [
        (function.is_static, "static "),
        (function.is_abstract, "abstract "),
        (function.is_override, "override "),
    ] {
        if on {
            text.push_str(word);
        }
    }
    text.push_str("function ");
    text.push_str(function.name.text(source));
    if !function.type_parameters.is_empty() {
        let names: Vec<&str> = function
            .type_parameters
            .iter()
            .map(|name| name.text(source))
            .collect();
        text.push_str(&format!("<{}>", names.join(", ")));
    }
    text.push_str(&format!(
        "({})",
        parameters_text(&function.parameters, source)
    ));
    if let Some(result) = &function.result {
        text.push_str(&format!(" {}", result.span.text(source)));
    }
    if function.throws.is_some() {
        text.push_str(" throws");
    }
    for constraint in &function.constraints {
        text.push_str(&format!(" {}", constraint.span.text(source)));
    }
    text
}

fn function_entry(function: &ast::Function, source: &str, linker: &Linker, from: &str) -> String {
    let names: Vec<&str> = function
        .parameters
        .iter()
        .map(|parameter| parameter.name.text(source))
        .collect();
    let heading = format!("{}({})", function.name.text(source), names.join(", "));
    entry(
        &heading,
        &function_signature(function, source),
        &function.doc,
        &function.parameters,
        function.result.as_ref().map(|result| ("Returns", result)),
        source,
        linker,
        from,
    )
}

fn property_entry(property: &ast::Property, source: &str, linker: &Linker, from: &str) -> String {
    let signature = format!(
        "{}{}{}: {} {}",
        visibility(&property.visibility),
        if property.is_static { "static " } else { "" },
        property.name.text(source),
        property.ty.span.text(source),
        accessors(&property.body)
    );
    entry(
        property.name.text(source),
        signature.trim_end(),
        &property.doc,
        &[],
        Some(("Type", &property.ty)),
        source,
        linker,
        from,
    )
}

fn constant_entry(constant: &ast::Const, source: &str, linker: &Linker, from: &str) -> String {
    let ty = constant
        .ty
        .as_ref()
        .map_or(String::new(), |ty| format!(": {}", ty.span.text(source)));
    let signature = format!(
        "{}const {}{ty} = {}",
        visibility(&constant.visibility),
        constant.name.text(source),
        constant.value.span.text(source)
    );
    entry(
        constant.name.text(source),
        &signature,
        &constant.doc,
        &[],
        None,
        source,
        linker,
        from,
    )
}

/// One member: its heading, its signature, its summary, then the sections
/// of its doc comment.
#[allow(clippy::too_many_arguments)]
fn entry(
    heading: &str,
    signature: &str,
    doc: &Option<Doc>,
    parameters: &[ast::Parameter],
    result: Option<(&str, &ast::Type)>,
    source: &str,
    linker: &Linker,
    from: &str,
) -> String {
    let mut text = format!("### {heading}\n\n```bazz\n{signature}\n```\n\n");
    let Some(doc) = doc else {
        return text;
    };
    if !doc.summary.is_empty() {
        text.push_str(&format!("{}\n\n", doc.summary));
    }
    if !parameters.is_empty() {
        text.push_str("| Parameter | Type | Description |\n|-----------|------|-------------|\n");
        for parameter in parameters {
            let name = parameter.name.text(source);
            let ty = parameter
                .ty
                .as_ref()
                .map_or(String::new(), |ty| linker.ty(ty, source, from));
            let described = doc
                .parameters
                .iter()
                .find(|documented| documented.name == name)
                .map_or(String::new(), |documented| one_line(&documented.text));
            text.push_str(&format!(
                "| `{name}` | {ty} | {} |\n",
                described.replace('|', "\\|")
            ));
        }
        text.push('\n');
    }
    let result = result.map(|(label, ty)| (label, linker.ty(ty, source, from)));
    doc_sections(&mut text, doc, result, linker, from, "####");
    text
}

/// What a doc comment says after its summary and its parameters: the
/// result, the exceptions, the remarks and the example. `level` is the
/// heading level of the sections that need one.
fn doc_sections(
    text: &mut String,
    doc: &Doc,
    result: Option<(&str, String)>,
    linker: &Linker,
    from: &str,
    level: &str,
) {
    if let Some(deprecated) = &doc.deprecated {
        let since = deprecated
            .since
            .as_ref()
            .map_or(String::new(), |version| format!(" since {version}"));
        text.push_str(&format!(
            "**Deprecated{since}:** {}\n\n",
            one_line(&deprecated.text)
        ));
    }
    match (result, &doc.returns) {
        (Some((label, ty)), Some(returns)) => {
            text.push_str(&format!("**{label}:** {ty}: {}\n\n", one_line(returns)))
        }
        (Some((label, ty)), None) => text.push_str(&format!("**{label}:** {ty}\n\n")),
        (None, Some(returns)) => text.push_str(&format!("**Returns:** {}\n\n", one_line(returns))),
        (None, None) => {}
    }
    if !doc.throws.is_empty() {
        text.push_str("**Throws:**\n\n");
        for thrown in &doc.throws {
            let class = linker
                .link(&thrown.class, from)
                .unwrap_or_else(|| format!("`{}`", thrown.class));
            text.push_str(&format!("- {class}: {}\n", one_line(&thrown.text)));
        }
        text.push('\n');
    }
    if let Some(remarks) = &doc.remarks {
        text.push_str(&format!("{level} Remarks\n\n{remarks}\n\n"));
    }
    if let Some(example) = &doc.example {
        text.push_str(&format!("{level} Example\n\n{example}\n\n"));
    }
}

/// The header of a type, as written: `public class List<T> : IEnumerable<T>`.
fn type_declaration(item: &Item, source: &str) -> String {
    let generic = |names: &[bazz_syntax::span::Span]| {
        if names.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = names.iter().map(|name| name.text(source)).collect();
            format!("<{}>", names.join(", "))
        }
    };
    let bases = |bases: &[ast::Type]| {
        if bases.is_empty() {
            String::new()
        } else {
            let bases: Vec<&str> = bases.iter().map(|base| base.span.text(source)).collect();
            format!(" : {}", bases.join(", "))
        }
    };
    match item {
        Item::Class(class) => format!(
            "{}{}{} {}{}{}",
            visibility(&class.visibility),
            if class.is_abstract { "abstract " } else { "" },
            if class.is_struct { "struct" } else { "class" },
            class.name.text(source),
            generic(&class.type_parameters),
            bases(&class.bases)
        ),
        Item::Interface(interface) => format!(
            "{}interface {}{}{}",
            visibility(&interface.visibility),
            interface.name.text(source),
            generic(&interface.type_parameters),
            bases(&interface.bases)
        ),
        Item::Enum(enumeration) => format!(
            "{}{}enum {}",
            visibility(&enumeration.visibility),
            if enumeration.is_open { "open " } else { "" },
            enumeration.name.text(source)
        ),
        _ => String::new(),
    }
}

/// The page of a namespace: its types with their summaries, then its
/// functions and constants, each in full.
fn index_page(
    namespace: &str,
    types: &[&TypePage],
    others: &[(&str, &Item)],
    path: &str,
    linker: &Linker,
) -> String {
    let title = if namespace.is_empty() {
        "Global namespace"
    } else {
        namespace
    };
    let description = if namespace.is_empty() {
        "The types, functions and constants of the global namespace.".to_string()
    } else {
        format!("The types, functions and constants of the namespace {namespace}.")
    };
    let mut text = frontmatter(title, &description);
    let errors = error_names(types);
    for (kind, heading) in [
        ("error", "Errors"),
        ("class", "Classes"),
        ("struct", "Structs"),
        ("interface", "Interfaces"),
        ("enum", "Enums"),
    ] {
        let listed: Vec<&&TypePage> = types
            .iter()
            .filter(|page| {
                let is_error = errors.contains(page.name);
                match kind {
                    "error" => is_error,
                    "class" => !is_error && type_kind(page.item) == kind,
                    _ => type_kind(page.item) == kind,
                }
            })
            .collect();
        if listed.is_empty() {
            continue;
        }
        text.push_str(&format!(
            "## {heading}\n\n| Type | Summary |\n|------|---------|\n"
        ));
        for page in listed {
            let link = format!("[{}]({})", page.name, relative(path, &page.path()));
            let summary = page
                .doc()
                .map_or(String::new(), |doc| first_sentence(&doc.summary));
            text.push_str(&format!("| {link} | {} |\n", summary.replace('|', "\\|")));
        }
        text.push('\n');
    }
    let mut functions = Vec::new();
    let mut constants = Vec::new();
    for &(source, item) in others {
        match item {
            Item::Function(function) if !is_private(&function.visibility) => {
                functions.push(function_entry(function, source, linker, path));
            }
            Item::Statement(ast::Statement {
                kind: ast::StatementKind::Const(constant),
                ..
            }) if !is_private(&constant.visibility) => {
                constants.push(constant_entry(constant, source, linker, path));
            }
            _ => {}
        }
    }
    for (heading, entries) in [("Constants", constants), ("Functions", functions)] {
        if !entries.is_empty() {
            text.push_str(&format!("## {heading}\n\n{}", entries.concat()));
        }
    }
    finish(text)
}

/// The classes of a namespace that are Errors, listed apart from the
/// other classes: those with `Error` for a base, directly or through
/// another class of the namespace, and those whose base is named
/// `...Error` (a base in another namespace cannot be followed from here,
/// and the library names every Error that way).
fn error_names<'a>(types: &[&TypePage<'a>]) -> std::collections::HashSet<&'a str> {
    let base_names = |page: &TypePage| -> Vec<String> {
        match page.item {
            Item::Class(class) if !class.is_struct => class
                .bases
                .iter()
                .filter_map(|base| match &base.kind {
                    ast::TypeKind::Named { path, .. } => path
                        .segments
                        .last()
                        .map(|segment| segment.text(page.source).to_string()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    };
    let mut errors = std::collections::HashSet::new();
    loop {
        let before = errors.len();
        for page in types {
            let is_error = page.name == "Error"
                || base_names(page)
                    .iter()
                    .any(|base| base.ends_with("Error") || errors.contains(base.as_str()));
            if is_error {
                errors.insert(page.name);
            }
        }
        if errors.len() == before {
            return errors;
        }
    }
}

fn type_kind(item: &Item) -> &'static str {
    match item {
        Item::Class(class) if class.is_struct => "struct",
        Item::Class(_) => "class",
        Item::Interface(_) => "interface",
        Item::Enum(_) => "enum",
        _ => "",
    }
}

#[cfg(test)]
mod tests;
