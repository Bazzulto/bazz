//! The library's declaration files: the surface of the namespace
//! `Bazzulto`, written in Bazz, parsed once.
//!
//! Entry points: `files` (every declaration file, parsed), `declared` (the
//! declaration of one type, by name), `members` (what a type declares,
//! with what it inherits) and `member_keys` (every member, as
//! `"String.Upper"`, the names bazz-vm binds its Rust functions to).
//!
//! The standard library is declared like a .NET reference assembly or
//! TypeScript's `lib.d.ts`: `library/Bazzulto/String.bazz` holds the class
//! `String`, each member with its signature and its `///` doc comment, and
//! no bodies (spec chapter 13, "How the library is declared"). These files
//! are the one source of truth for the library's signatures and its
//! documentation. The checker reads its signatures from them
//! (`typecheck/library.rs`), `bazz doc` turns their doc comments into pages,
//! and bazz-vm implements each member in Rust, bound by its key.
//!
//! Why `include_str!`, and not files read when `bazz` starts? `bazz` is one
//! executable that works anywhere, Bazzulto included, with nothing to
//! install next to it. The text of the files is compiled into it.
//!
//! A mistake in a declaration file is a mistake in the compiler, not in
//! your program, so it is not a diagnostic: `files` panics with the
//! rendered message, and every test fails until it is fixed.

use std::sync::OnceLock;

use bazz_syntax::ast::{self, Item, Member};
use bazz_syntax::parser::parse_library;

/// One declaration file, parsed.
pub struct LibraryFile {
    /// From `library/`: `Bazzulto/String.bazz`.
    pub path: &'static str,
    pub source: &'static str,
    pub file: ast::File,
}

/// Lists the files in `library/Bazzulto/`, one per type, compiled in.
macro_rules! declaration_files {
    ($($name:literal),* $(,)?) => {
        &[$((
            concat!("Bazzulto/", $name, ".bazz"),
            include_str!(concat!("../../../library/Bazzulto/", $name, ".bazz")),
        )),*]
    };
}

/// Every declaration file. A test checks that this list and the folder
/// agree, so a file added to `library/` cannot be forgotten here.
pub const SOURCES: &[(&str, &str)] = declaration_files![
    "Object",
    "Int",
    "Float",
    "Byte",
    "Int8",
    "Int16",
    "Int32",
    "UInt16",
    "UInt32",
    "UInt64",
    "Float32",
    "Bool",
    "Char",
    "String",
    "Error",
    "List",
    "Range",
    "Type",
    "Console",
    "Debug",
    "ArgumentError",
    "AssertionError",
    "ConversionError",
    "DivideByZeroError",
    "FormatError",
    "IndexError",
    "NotFoundError",
    "OverflowError",
    "SwitchError",
    "UnsetFieldError",
    "IEnumerable",
    "IEnumerator",
    "IParsable",
];

/// The declaration files of the types that are real classes, structs and
/// enums of the program, as if you had written them in a file of your
/// own: the collections, `Math`, `Random`, the time types, `Bazzulto.IO`
/// and `Bazzulto.Text`. Each member has no body, as in the files above,
/// and bazz-vm runs it in Rust, bound by its key. The names include the
/// folder of the namespace: `Collections/Stack`.
///
/// Why two lists? The first list holds the types the language itself needs
/// (literals and operators make an `Int` or a `List`), which have a `Type`
/// of their own in the checker. The classes of this list need nothing of
/// the sort: the checker reads them with the same phases as your files,
/// so generics, structs, inheritance and `import` work for them as they
/// do for yours. `check` adds them to every program.
#[rustfmt::skip]
pub const PROGRAM_SOURCES: &[(&str, &str)] = declaration_files![
    "CommandLine/Command",
    "CommandLine/ParseResult",
    "Collections/Dictionary",
    "Collections/KeyNotFoundError",
    "Collections/Queue",
    "Collections/Set",
    "Collections/SnapshotEnumerator",
    "Collections/Stack",
    "Collections/TableEnumerator",
    "Text/Match",
    "Text/Regex",
    "Text/Json/JsonArray",
    "Text/Json/JsonNode",
    "Text/Json/JsonObject",
    "Text/Json/JsonValue",
    "Text/StringBuilder",
    "Environment",
    "IO/Directory",
    "IO/File",
    "IO/FileWriter",
    "IO/IOError",
    "IO/LineEnumerator",
    "IO/LineReader",
    "IO/Path",
    "Diagnostics/Process",
    "Diagnostics/ProcessResult",
    "Diagnostics/ProcessStartInfo",
    "Duration",
    "DayOfWeek",
    "DateTime",
    "Date",
    "Time",
    "Timezone",
    "DateTimeLocal",
    "Stopwatch",
    "Math",
    "Terminal",
    "TerminalColor",
    "Random",
];

/// Other names of three library types (spec chapter 3, "Sized numbers"):
/// `Int64` is `Int`, `Float64` is `Float`, `UInt8` is `Byte`. A name is not
/// a declaration, so they live here and not in a file.
pub const ALIASES: [(&str, &str); 3] = [("Int64", "Int"), ("Float64", "Float"), ("UInt8", "Byte")];

/// Two enums only the checker's unit tests see, one open and one closed,
/// so the rule for open enums (E0077) is tested before the library
/// declares its first enum.
#[cfg(test)]
const TEST_ENUMS: (&str, &str) = (
    "Bazzulto/TestEnums.bazz",
    "namespace Bazzulto\n\npublic open enum TestOpenKind { First, Second }\n\npublic enum TestClosedSide { Left, Right }\n",
);

/// Deprecated members only the checker's unit tests see (W0013 for the
/// library, spec chapter 19): no real member of the library is deprecated
/// yet. `String` gets a method, a property and a static function,
/// `OverflowError` a deprecated constructor, and the enums below have a
/// deprecated value and are deprecated as a whole.
#[cfg(test)]
const TEST_DEPRECATED_STRING_MEMBERS: &str = "
  /// A method for the tests.
  ///
  /// - Deprecated 0.1: use `Lower`
  public function TestOld() String

  /// A property for the tests.
  ///
  /// - Deprecated 0.1: use `Length`
  public TestOldSize: Int { get; }

  /// A static function for the tests.
  ///
  /// - Deprecated: use `Format`
  public static function TestOldStatic() String
}
";

#[cfg(test)]
const TEST_DEPRECATED_ENUMS: (&str, &str) = (
    "Bazzulto/TestDeprecated.bazz",
    "namespace Bazzulto\n\n/// An enum for the tests.\npublic enum TestKind {\n  /// A value for the tests.\n  ///\n  /// - Deprecated 0.1: use `Fresh`\n  Stale,\n  /// A value for the tests.\n  Fresh\n}\n\n/// An enum for the tests.\n///\n/// - Deprecated 0.1: use `TestKind`\npublic enum TestOldKind {\n  /// A value for the tests.\n  One\n}\n",
);

/// The text of a declaration file; in the unit tests, `String` also
/// declares the deprecated members above.
#[cfg(test)]
fn test_source(path: &'static str, source: &'static str) -> &'static str {
    if path == "Bazzulto/OverflowError.bazz" {
        let old = "  public new(message: String)";
        let new = "  ///\n  /// - Deprecated 0.1: use `Error`\n  public new(message: String)";
        return Box::leak(source.replace(old, new).into_boxed_str());
    }
    if path != "Bazzulto/String.bazz" {
        return source;
    }
    let body = source
        .trim_end()
        .strip_suffix('}')
        .expect("a class ends with }");
    Box::leak(format!("{body}{TEST_DEPRECATED_STRING_MEMBERS}").into_boxed_str())
}

/// A program declaration file, parsed.
pub fn program_files() -> &'static [LibraryFile] {
    static FILES: OnceLock<Vec<LibraryFile>> = OnceLock::new();
    FILES.get_or_init(|| parse_all(PROGRAM_SOURCES.iter()))
}

/// Every file of both lists, for the pages of `bazz doc` and for the
/// tests that check the binding.
pub fn all_files() -> impl Iterator<Item = &'static LibraryFile> {
    files().iter().chain(program_files())
}

/// Every type of both lists, in order.
pub fn all_declarations() -> impl Iterator<Item = Declared> {
    all_files().flat_map(|file| {
        file.file
            .items
            .iter()
            .filter(|item| !matches!(item, Item::Statement(_) | Item::Function(_)))
            .map(move |item| Declared { file, item })
    })
}

fn parse_all<'a>(
    sources: impl Iterator<Item = &'a (&'static str, &'static str)>,
) -> Vec<LibraryFile> {
    sources
        .map(|&(path, source)| {
            let (file, diagnostics) = parse_library(source);
            if let Some(first) = diagnostics.first() {
                panic!(
                    "the library declaration file {path} has a mistake:\n{}",
                    first.render(path, source)
                );
            }
            LibraryFile { path, source, file }
        })
        .collect()
}

/// Every declaration file, parsed the first time it is asked for.
pub fn files() -> &'static [LibraryFile] {
    static FILES: OnceLock<Vec<LibraryFile>> = OnceLock::new();
    FILES.get_or_init(|| {
        let sources = SOURCES.iter();
        #[cfg(test)]
        let sources = sources.chain([&TEST_ENUMS, &TEST_DEPRECATED_ENUMS]);
        #[cfg(test)]
        let sources: Vec<(&str, &str)> = sources
            .map(|&(path, source)| (path, test_source(path, source)))
            .collect();
        #[cfg(test)]
        let sources = sources.iter();
        parse_all(sources)
    })
}

/// The name a library type is declared with: `Int` for `Int64`.
pub fn canonical(name: &str) -> &str {
    ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, declared)| declared)
}

/// The declaration of a library type, and the file it is in.
#[derive(Clone, Copy)]
pub struct Declared {
    pub file: &'static LibraryFile,
    pub item: &'static Item,
}

impl Declared {
    /// Its name, as written in the file.
    pub fn name(self) -> &'static str {
        let span = match self.item {
            Item::Class(class) => class.name,
            Item::Interface(interface) => interface.name,
            Item::Enum(declaration) => declaration.name,
            _ => unreachable!("a library file declares types"),
        };
        span.text(self.file.source)
    }

    /// The names of its type parameters: the `T` of `List<T>`.
    pub fn type_parameters(self) -> Vec<&'static str> {
        let spans = match self.item {
            Item::Class(class) => &class.type_parameters,
            Item::Interface(interface) => &interface.type_parameters,
            _ => return Vec::new(),
        };
        spans
            .iter()
            .map(|span| span.text(self.file.source))
            .collect()
    }

    /// What comes after its `:`, in order.
    pub fn bases(self) -> &'static [ast::Type] {
        match self.item {
            Item::Class(class) => &class.bases,
            Item::Interface(interface) => &interface.bases,
            _ => &[],
        }
    }
}

/// Every type the library declares, in the order of `SOURCES`.
pub fn declarations() -> impl Iterator<Item = Declared> {
    files().iter().flat_map(|file| {
        file.file
            .items
            .iter()
            .filter(|item| !matches!(item, Item::Statement(_) | Item::Function(_)))
            .map(move |item| Declared { file, item })
    })
}

/// The library type called `name` (or one of its other names).
pub fn declared(name: &str) -> Option<Declared> {
    let name = canonical(name);
    declarations().find(|declared| declared.name() == name)
}

/// The members of a class or struct of the library: its own, then those
/// of its base class, so `IndexError` has the `Message` of `Error`. Each
/// one comes with the declaration it is written in, for its source text.
pub fn members(name: &str) -> Vec<(Declared, &'static Member)> {
    let mut found = Vec::new();
    let mut next = declared(name);
    while let Some(declared) = next {
        let Item::Class(class) = declared.item else {
            break;
        };
        found.extend(class.members.iter().map(|member| (declared, member)));
        next = class.bases.first().and_then(|base| match &base.kind {
            ast::TypeKind::Named { path, .. } => {
                let base = self::declared(path.span.text(declared.file.source))?;
                matches!(base.item, Item::Class(_)).then_some(base)
            }
            _ => None,
        });
    }
    found
}

/// The name of a member, as its key uses it: `new` for a constructor.
pub fn member_name(source: &'static str, member: &'static Member) -> &'static str {
    match member {
        Member::Method(function) => function.name.text(source),
        Member::Property(property) => property.name.text(source),
        Member::Constructor(_) => "new",
        Member::Field(field) => field.name.text(source),
        Member::Const(constant) => constant.name.text(source),
        Member::Indexer(_) => "this",
    }
}

/// Every member a class or struct of the library declares itself, as
/// `"Type.Member"`: `"String.Upper"`, `"Error.new"`. An overload is one
/// key: the Rust function behind it tells the forms apart. Interfaces and
/// enums have none: your classes implement an interface, and an enum's
/// values need no code. bazz-vm binds one Rust function to each key, and
/// its tests check that the two lists agree.
pub fn member_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for declared in all_declarations() {
        let Item::Class(class) = declared.item else {
            continue;
        };
        for member in class
            .members
            .iter()
            .filter(|member| !matches!(member, Member::Field(_)))
        {
            let key = format!(
                "{}.{}",
                declared.name(),
                member_name(declared.file.source, member)
            );
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys
}

#[cfg(test)]
mod tests;
