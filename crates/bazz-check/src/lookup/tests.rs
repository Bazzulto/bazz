//! Tests for name lookup: the order of spec chapter 11, visibility,
//! ambiguity, qualified names, and type positions.

use crate::symbols::SymbolKind;
use crate::tests::{codes, declared_on, messages, rendered, resolved, run, script_codes};

#[test]
fn an_undefined_name_reads_like_the_golden_example() {
    assert_eq!(
        rendered(&[("main.bazz", "Console.WriteLine(undefinedThing)\n")]),
        "\
error[E0010]: `undefinedThing` is not defined
 --> main.bazz:1:19
  |
1 | Console.WriteLine(undefinedThing)
  |                   ^^^^^^^^^^^^^^ no variable, function or class has this name here
  |
  = help: check the spelling, or declare it before this line: `var undefinedThing = ...`
"
    );
    assert_eq!(script_codes("var x: Missing\n"), ["E0010"]);
    assert_eq!(
        script_codes("Console.WriteLine(later)\nvar later = 1\n"),
        ["E0010"]
    );
}

#[test]
fn a_local_wins_over_a_member_which_wins_over_the_script() {
    let source = "var size = 1
class Box {
  size: Int
  function Get() Int { return size }
  function Local(size: Int) Int { return size }
}
function Free() Int { return size }
";
    let result = run(&[("main.bazz", source)]);
    let kind_of = |occurrence| &resolved(&result, 0, "size", occurrence).unwrap().kind;
    assert!(matches!(kind_of(2), SymbolKind::Field));
    assert!(matches!(kind_of(4), SymbolKind::Parameter));
    assert!(matches!(kind_of(5), SymbolKind::Variable));
}

#[test]
fn the_own_namespace_wins_over_an_import() {
    let files = [
        (
            "A/A.bazz",
            "namespace A\n\nimport B\n\nfunction Helper() { }\nfunction Use() { Helper() }\n",
        ),
        ("B/B.bazz", "namespace B\n\npublic function Helper() { }\n"),
    ];
    let result = run(&files);
    let helper = resolved(&result, 0, "Helper", 1).unwrap();
    assert_eq!(declared_on(&result, helper), ("A/A.bazz".into(), 5));
    // The import is then unused.
    assert_eq!(codes(&files), ["W0002"]);
}

#[test]
fn the_library_namespace_is_visible_everywhere_but_can_be_declared_over() {
    assert_eq!(
        script_codes("var n = (try Int.Parse(\"1\")).OrElse(0)\nConsole.WriteLine(new Error(\"x\"))\nthrow new IndexError(\"stop\")\n"),
        [] as [&str; 0]
    );
    // A class of your own called `Console` comes before the implicit
    // import of `Bazzulto`, so it hides the library's.
    let result = run(&[(
        "main.bazz",
        "class Console {\n  public static function WriteLine(x: Int) { }\n}\nConsole.WriteLine(1)\n",
    )]);
    assert!(result.diagnostics.is_empty());
    assert!(matches!(
        resolved(&result, 0, "Console", 1).unwrap().kind,
        SymbolKind::Class(_)
    ));
}

#[test]
fn a_type_position_only_sees_types() {
    let result = run(&[(
        "main.bazz",
        "class Circle { }\nfunction F(Circle: Int) {\n  var c: Circle\n}\n",
    )]);
    assert!(matches!(
        resolved(&result, 0, "Circle", 2).unwrap().kind,
        SymbolKind::Class(_)
    ));
    assert_eq!(
        script_codes("var Thing = 1\nvar t: Thing\n"),
        ["W0006", "E0010"]
    );
    assert_eq!(
        script_codes("var e: Error = new Error(\"x\")\nvar xs: List<String>\n"),
        [] as [&str; 0]
    );
}

/// Two namespaces with a public `Stream`, for ambiguity.
const NET_AND_FILES: [(&str, &str); 2] = [
    (
        "Net/Stream.bazz",
        "namespace Workshop.Net\n\npublic class Stream { }\n",
    ),
    (
        "Files/Stream.bazz",
        "namespace Workshop.Files\n\npublic class Stream { }\n",
    ),
];

fn with_streams(main: &'static str) -> Vec<&'static str> {
    codes(&[("main.bazz", main), NET_AND_FILES[0], NET_AND_FILES[1]])
}

#[test]
fn a_name_two_imports_bring_in_is_e0022_only_where_it_is_used() {
    let main = "import Workshop.Net\nimport Workshop.Files\n\nvar s = new Stream()\n";
    assert_eq!(
        rendered(&[("main.bazz", main), NET_AND_FILES[0], NET_AND_FILES[1]]),
        "\
error[E0022]: `Stream` is ambiguous
 --> main.bazz:4:13
  |
4 | var s = new Stream()
  |             ^^^^^^ Workshop.Files and Workshop.Net both have `Stream`
  |
  = help: qualify it, such as `Files.Stream`, or import one under another name: `import Workshop.Net.Stream as NetStream`
"
    );
    assert_eq!(with_streams("import Workshop.Net\nimport Workshop.Files\n\nvar s = new Net.Stream()\nvar f = new Files.Stream()\n"), [] as [&str; 0]);
    assert_eq!(
        with_streams("import Workshop.Net\nimport Workshop.Files.Stream as FileStream\n\nvar s = new Stream()\nvar f = new FileStream()\n"),
        [] as [&str; 0]
    );
}

#[test]
fn a_scoped_import_collides_with_a_file_import_only_inside_its_block() {
    let main = "import Workshop.Net\n\nvar s = new Stream()\nfunction Copy() {\n  import Workshop.Files\n  var f = new Stream()\n}\n";
    assert_eq!(with_streams(main), ["E0022"]);
    let apart = "var s = 1\nfunction A() {\n  import Workshop.Net\n  var a = new Stream()\n}\nfunction B() {\n  import Workshop.Files\n  var b = new Stream()\n}\n";
    assert_eq!(with_streams(apart), [] as [&str; 0]);
}

/// A base class in one namespace and classes deriving from it elsewhere.
const STORE: (&str, &str) = (
    "Store/Inventory.bazz",
    "namespace Store

public class Inventory {
  items: Int = 0
  protected label: String = \"\"
  internal count: Int = 0
  public owner: String = \"\"
}

public class Shelf : Inventory {
  function Read() Int { return count }
}
",
);

#[test]
fn members_are_visible_as_chapter_11_says() {
    let derived = |body: &str| {
        let source = format!("namespace Shop\n\nimport Store\n\nclass Stall : Inventory {{\n  function Read() {{ {body} }}\n}}\n");
        let source: &'static str = Box::leak(source.into_boxed_str());
        messages(&[STORE, ("Shop/Stall.bazz", source)])
    };
    // `protected` follows inheritance, even into another namespace.
    assert_eq!(
        derived("Console.WriteLine(\"{label} {owner}\")"),
        [] as [&str; 0]
    );
    assert_eq!(
        derived("Console.WriteLine(items)"),
        ["`items` is private to Inventory"]
    );
    assert_eq!(
        derived("Console.WriteLine(count)"),
        ["`count` is internal to Store"]
    );
}

#[test]
fn a_protected_member_is_hidden_from_a_class_that_does_not_derive() {
    let source = "class Animal {\n  protected function Sound() { }\n}\nclass Robot {\n  function Sound2() { Sound() }\n}\n";
    // Robot does not derive from Animal, so `Sound` is not one of its
    // members at all: lookup does not even find it.
    assert_eq!(script_codes(source), ["E0010"]);
    let derived = "class Animal {\n  protected function Sound() { }\n  function Secret() { }\n}\nclass Dog : Animal {\n  function Bark() { Sound() }\n  function Peek() { Secret() }\n}\n";
    assert_eq!(
        messages(&[("main.bazz", derived)]),
        ["`Secret` is private to Animal"]
    );
}

#[test]
fn main_sees_only_public_declarations_of_a_namespace() {
    let library = (
        "Lib/Lib.bazz",
        "namespace Lib\n\npublic function Shown() { }\nfunction Kept() { }\n",
    );
    assert_eq!(
        codes(&[("main.bazz", "import Lib\nShown()\n"), library]),
        [] as [&str; 0]
    );
    assert_eq!(
        messages(&[
            ("main.bazz", "import Lib\nShown()\nKept()\nLib.Kept()\n"),
            library
        ]),
        ["`Kept` is internal to Lib", "`Kept` is internal to Lib"]
    );
    // Only an internal name is used: the import is not "never used" too.
    let only_hidden = [("main.bazz", "import Lib\nKept()\n"), library];
    assert_eq!(codes(&only_hidden), ["E0021"]);
}

#[test]
fn an_abstract_class_calls_the_methods_its_interfaces_declare() {
    let files = [
        ("Api/Store.bazz", "namespace Api\n\npublic interface IStore {\n  function Get() Int\n  internal function Compact()\n}\n"),
        ("Impl/Cache.bazz", "namespace Impl\n\nimport Api\n\npublic abstract class Cache : IStore {\n  function Both() { Get()\n Compact() }\n}\n"),
    ];
    assert_eq!(messages(&files), ["`Compact` is internal to Api"]);
}

#[test]
fn a_qualified_name_must_exist_in_its_namespace() {
    let files = [
        ("main.bazz", "import Lib as L\nL.Missing()\n"),
        ("Lib/Lib.bazz", "namespace Lib\n\npublic function F() { }\n"),
    ];
    assert_eq!(messages(&files), ["`Missing` is not defined in Lib"]);
}

#[test]
fn a_qualifier_two_imports_share_is_ambiguous_and_a_local_wins_over_it() {
    let libraries = [
        (
            "A/Net/Net.bazz",
            "namespace A.Net\n\npublic function Open() { }\n",
        ),
        (
            "B/Net/Net.bazz",
            "namespace B.Net\n\npublic function Open() { }\n",
        ),
    ];
    let main = "import A.Net\nimport B.Net\n\nNet.Open()\nA.Net.Open()\n";
    assert_eq!(
        messages(&[("main.bazz", main), libraries[0], libraries[1]]),
        ["`Net` is ambiguous"]
    );
    // The local `Net` wins, so `.Open` is a member of an Int, which phase
    // C does not find (E0010), and the import is unused.
    let shadowed = "import A.Net\n\nvar Net = 1\nConsole.WriteLine(Net.Open)\n";
    assert_eq!(
        codes(&[("main.bazz", shadowed), libraries[0]]),
        ["W0002", "W0006", "E0010"]
    );
}

#[test]
fn every_file_sees_the_global_namespace_and_main_is_in_it() {
    let files = [
        ("main.bazz", "Helper()\nShared()\n"),
        (
            "Tools.bazz",
            "function Helper() { }\npublic function Shared() { }\nfunction Use() { Main() }\n",
        ),
        (
            "Lib/Lib.bazz",
            "namespace Lib\n\nfunction F() {\n  Shared()\n  Helper()\n}\n",
        ),
        ("Other.bazz", "function Main() { }\n"),
    ];
    // main.bazz sees internal and public global declarations without an
    // import; another namespace sees only the public ones.
    assert_eq!(
        messages(&files),
        [
            "`Tools.bazz` has no `namespace` line",
            "`Helper` is internal to the global namespace",
            "`Other.bazz` has no `namespace` line",
        ]
    );
}

#[test]
fn only_an_imported_namespace_qualifies_a_name() {
    let library = ("Lib/Lib.bazz", "namespace Lib\n\npublic function F() { }\n");
    // Neither a selective import nor the own namespace makes a qualifier.
    assert_eq!(
        codes(&[("main.bazz", "import Lib.{F}\nF()\nLib.F()\n"), library]),
        ["E0010"]
    );
    let own = (
        "Lib/Other.bazz",
        "namespace Lib\n\nfunction G() { Lib.F() }\n",
    );
    assert_eq!(codes(&[library, own]), ["E0010"]);
}
