//! Tests for phase A: namespaces and their folders, top-level visibility,
//! statements outside main.bazz, and names declared twice.

use crate::tests::{codes, rendered, script_codes};

#[test]
fn a_file_in_a_matching_folder_gets_no_warning() {
    let fits = [
        ("Shapes/Circle.bazz", "namespace Shapes\n"),
        ("Shapes/Square.bazz", "namespace Workshop.Shapes\n"),
        ("Net/Tcp/Socket.bazz", "namespace Workshop.Net.Tcp\n"),
        ("Root.bazz", "namespace Anything.At.All\n"),
    ];
    for file in fits {
        assert_eq!(codes(&[file]), [] as [&str; 0], "{}", file.0);
    }
}

#[test]
fn a_namespace_that_does_not_match_its_folder_is_w0001() {
    let files = [("Misc/Tools.bazz", "namespace Workshop.Utils\n")];
    assert_eq!(
        rendered(&files),
        "\
warning[W0001]: namespace Workshop.Utils does not match the folder `Misc/`
 --> Misc/Tools.bazz:1:1
  |
1 | namespace Workshop.Utils
  | ^^^^^^^^^^^^^^^^^^^^^^^^ this file is in the folder `Misc/`
  |
  = help: move the file to `Utils/`, or change the namespace to end in `Misc`
"
    );
    let nested = [("Net/Tcp/Socket.bazz", "namespace Workshop.Net.Udp\n")];
    assert!(rendered(&nested).contains("move the file to `Net/Udp/`"));
}

#[test]
fn a_file_other_than_main_without_a_namespace_line_is_w0004() {
    assert_eq!(
        codes(&[("Tools/Helpers.bazz", "function Help() { }\n")]),
        ["W0004"]
    );
    assert!(rendered(&[("Tools/Helpers.bazz", "")]).contains("such as `namespace Tools`"));
    assert_eq!(script_codes("Console.WriteLine(1)\n"), [] as [&str; 0]);
}

#[test]
fn a_statement_outside_main_is_e0025() {
    let files = [(
        "Shapes/Circle.bazz",
        "namespace Shapes\n\nConsole.WriteLine(\"hi\")\nconst PI = 3.14\n",
    )];
    assert_eq!(
        rendered(&files),
        "\
error[E0025]: `Shapes/Circle.bazz` has a statement at the top level
 --> Shapes/Circle.bazz:3:1
  |
3 | Console.WriteLine(\"hi\")
  | ^^^^^^^^^^^^^^^^^^^^^^^ only main.bazz runs statements
  |
  = help: move it into a function, or into main.bazz
"
    );
}

#[test]
fn top_level_visibility_follows_chapter_11() {
    let library = |source: &str| codes(&[("Lib/Lib.bazz", &format!("namespace Lib\n{source}"))]);
    assert_eq!(library("public function F() { }\n"), [] as [&str; 0]);
    assert_eq!(library("function F() { }\n"), [] as [&str; 0]);
    assert_eq!(library("internal class C { }\n"), ["W0003"]);
    assert_eq!(library("protected function F() { }\n"), ["E0024"]);
    assert_eq!(library("private const MAX = 3\n"), ["E0053"]);
    // The script takes no modifier at all.
    assert_eq!(script_codes("public function F() { }\n"), ["E0053"]);
    assert_eq!(script_codes("protected interface IThing { }\n"), ["E0024"]);
}

#[test]
fn protected_at_the_top_level_reads_like_the_registry_example() {
    assert_eq!(
        rendered(&[("main.bazz", "protected function Helper() { }\n")]),
        "\
error[E0024]: `protected` does not apply to a top-level function
 --> main.bazz:1:1
  |
1 | protected function Helper() { }
  | ^^^^^^^^^ there is no class to derive from here
  |
  = help: remove `protected`: `Helper` is already visible to its whole namespace
"
    );
}

#[test]
fn a_name_declared_twice_in_a_namespace_is_e0018_even_across_files() {
    let files = [
        (
            "Shapes/Circle.bazz",
            "namespace Shapes\n\npublic class Circle { }\n",
        ),
        (
            "Shapes/Other.bazz",
            "namespace Shapes\n\nfunction Circle() { }\n",
        ),
    ];
    assert_eq!(
        rendered(&files),
        "\
error[E0018]: `Circle` is declared twice
 --> Shapes/Other.bazz:3:10
  |
3 | function Circle() { }
  |          ^^^^^^ the first `Circle` is in Shapes/Circle.bazz:3
  |
  = help: give one of them another name, or remove one
"
    );
}

#[test]
fn the_script_shares_one_set_of_names() {
    // A variable and a function cannot share a name without one of them
    // breaking the naming rule too (W0006).
    assert_eq!(
        script_codes("var total = 0\nfunction total() { }\n"),
        ["W0006", "E0018"]
    );
    assert_eq!(
        script_codes("const MAX = 1\nvar MAX = 2\n"),
        ["W0006", "E0018"]
    );
    assert_eq!(
        script_codes("var _, a = (1, 2)\nvar _, b = (1, 2)\n"),
        [] as [&str; 0]
    );
}

#[test]
fn members_and_type_parameters_are_declared_once() {
    assert_eq!(
        script_codes("class Point {\n  x: Int\n  function x() { }\n}\n"),
        ["W0006", "E0018"]
    );
    assert_eq!(script_codes("class Pair<T, T> { }\n"), ["E0018"]);
    assert_eq!(
        script_codes("interface IShape {\n  function Area() Float\n  function Area() Int\n}\n"),
        ["E0018"]
    );
    // Constructors and methods may be overloaded, but not with the same
    // parameter types (phase C).
    let overloads = "class Point {\n  new() { }\n  new(x: Int) { }\n  function F() { }\n  function F(x: Int) { }\n}\n";
    assert_eq!(script_codes(overloads), Vec::<&str>::new());
    let two_constructors = "class Point {\n  new(x: Int) { }\n  new(y: Int) { }\n}\n";
    assert_eq!(
        rendered(&[("main.bazz", two_constructors)]),
        "\
error[E0018]: `Point` has two constructors with the same parameters
 --> main.bazz:3:3
  |
3 |   new(y: Int) { }
  |   ^^^ the first one is on line 2
  |
  = help: give one of them other parameter types, or merge the two into one
"
    );
}

#[test]
fn a_namespace_line_in_main_is_e0026() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            "namespace Workshop.App\n\nConsole.WriteLine(1)\n"
        )]),
        "\
error[E0026]: main.bazz cannot have a `namespace` line
 --> main.bazz:1:1
  |
1 | namespace Workshop.App
  | ^^^^^^^^^^^^^^^^^^^^^^ main.bazz is in the global namespace
  |
  = help: remove this line, and move what belongs to a namespace into a file of its own
"
    );
}

#[test]
fn a_namespace_of_your_own_cannot_be_inside_bazzulto_e0060() {
    assert_eq!(
        codes(&[("Shapes/Circle.bazz", "namespace Shapes\n")]),
        Vec::<&str>::new()
    );
    assert_eq!(
        rendered(&[("Shapes/Circle.bazz", "namespace Bazzulto.Shapes\n")]),
        "\
error[E0060]: the namespace `Bazzulto.Shapes` belongs to the library
 --> Shapes/Circle.bazz:1:1
  |
1 | namespace Bazzulto.Shapes
  | ^^^^^^^^^^^^^^^^^^^^^^^^^ `Bazzulto` and the namespaces inside it are the standard library
  |
  = help: name it after your program instead, such as `namespace Shapes`
"
    );
    assert_eq!(codes(&[("Lib.bazz", "namespace Bazzulto\n")]), ["E0060"]);
}
