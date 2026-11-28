//! Tests for imports: the forms of spec chapter 11, unknown namespaces and
//! names, cycles, and imports nothing uses.

use crate::tests::{codes, declared_on, messages, rendered, resolved, run};

/// A namespace with one public and one internal function, for imports.
const GEOMETRY: (&str, &str) = (
    "Geometry/Math.bazz",
    "namespace Bazzulto.Geometry\n\npublic function Square(x: Float) Float { return x * x }\npublic const PI = 3.14\nfunction Helper() { }\n",
);

fn with_geometry(main: &str) -> Vec<&'static str> {
    let main: &'static str = Box::leak(main.to_string().into_boxed_str());
    codes(&[("main.bazz", main), GEOMETRY])
}

#[test]
fn every_import_form_brings_in_what_the_spec_says() {
    let ok: [&str; 0] = [];
    assert_eq!(
        with_geometry("import Bazzulto.Geometry\nConsole.WriteLine(Square(PI))\n"),
        ok
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry\nConsole.WriteLine(Geometry.Square(1.0))\n"),
        ok
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry\nConsole.WriteLine(Bazzulto.Geometry.PI)\n"),
        ok
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry as Geo\nConsole.WriteLine(Geo.Square(Geo.PI))\n"),
        ok
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.{PI, Square}\nConsole.WriteLine(Square(PI))\n"),
        ok
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.Square\nConsole.WriteLine(Square(1.0))\n"),
        ok
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.Square as Sq\nConsole.WriteLine(Sq(1.0))\n"),
        ok
    );
}

#[test]
fn an_alias_or_a_selective_import_brings_in_nothing_else() {
    assert_eq!(
        with_geometry(
            "import Bazzulto.Geometry as Geo\nConsole.WriteLine(\"{Square(1.0)} {Geo.PI}\")\n"
        ),
        ["E0010"]
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.{PI}\nConsole.WriteLine(Square(PI))\n"),
        ["E0010"]
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.Square as Sq\nConsole.WriteLine(\"{Square(1.0)} {Sq(1.0)}\")\n"),
        ["E0010"]
    );
}

#[test]
fn an_import_of_a_namespace_that_does_not_exist_is_e0020() {
    assert_eq!(
        rendered(&[("main.bazz", "import Bazzulto.Nope\n")]),
        "\
error[E0020]: the namespace `Bazzulto.Nope` does not exist
 --> main.bazz:1:8
  |
1 | import Bazzulto.Nope
  |        ^^^^^^^^^^^^^ no file of the program declares this namespace
  |
  = help: check the spelling; a namespace exists once a file starts with `namespace Bazzulto.Nope`
"
    );
    assert_eq!(codes(&[("main.bazz", "import Nope.{A, B}\n")]), ["E0020"]);
    assert_eq!(codes(&[("main.bazz", "import Nope as N\n")]), ["E0020"]);
}

#[test]
fn an_imported_name_must_exist_and_be_public() {
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.{PI, Cube}\nConsole.WriteLine(PI)\n"),
        ["E0010"]
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.Helper\n"),
        ["E0021"]
    );
    assert_eq!(
        messages(&[("main.bazz", "import Bazzulto.Geometry.Helper\n"), GEOMETRY]),
        ["`Helper` is internal to Bazzulto.Geometry"]
    );
}

#[test]
fn an_import_nothing_uses_is_w0002() {
    assert_eq!(
        rendered(&[("main.bazz", "import Bazzulto.Geometry\n"), GEOMETRY]),
        "\
warning[W0002]: the import of `Bazzulto.Geometry` is never used
 --> main.bazz:1:1
  |
1 | import Bazzulto.Geometry
  | ^^^^^^^^^^^^^^^^^^^^^^^^ no name here comes from it
  |
  = help: remove `import Bazzulto.Geometry`
"
    );
    // A broken import was already reported, so it is not unused as well.
    assert_eq!(codes(&[("main.bazz", "import Nope\n")]), ["E0020"]);
}

#[test]
fn a_scoped_import_is_visible_only_in_its_block_from_its_line_on() {
    let source = "function Backup() {\n  import Bazzulto.Geometry\n  Console.WriteLine(Square(1.0))\n}\nConsole.WriteLine(Square(2.0))\n";
    assert_eq!(with_geometry(source), ["E0010"]);
    let too_early =
        "function Backup() {\n  Console.WriteLine(Square(1.0))\n  import Bazzulto.Geometry\n  Console.WriteLine(PI)\n}\n";
    assert_eq!(with_geometry(too_early), ["E0010"]);
    let result = run(&[("main.bazz", source), GEOMETRY]);
    let square = resolved(&result, 0, "Square", 0).expect("resolved in the block");
    assert_eq!(
        declared_on(&result, square),
        ("Geometry/Math.bazz".into(), 3)
    );
}

#[test]
fn namespaces_that_import_each_other_are_e0023() {
    let files = [
        ("Shapes/Shape.bazz", "namespace Shapes\n\nimport Geometry\n\npublic class Shape { }\nfunction F() { G() }\n"),
        ("Geometry/Math.bazz", "namespace Geometry\n\nimport Shapes\n\npublic function G() { }\nfunction H(s: Shape) { }\n"),
    ];
    assert_eq!(
        rendered(&files),
        "\
error[E0023]: namespaces import each other in a cycle: Geometry -> Shapes -> Geometry
 --> Shapes/Shape.bazz:3:1
  |
3 | import Geometry
  | ^^^^^^^^^^^^^^^ this import closes the cycle
  |
  = help: move what they share to a third namespace that both import
"
    );
}

#[test]
fn a_longer_cycle_shows_its_whole_path_once() {
    let files = [
        (
            "A/A.bazz",
            "namespace A\n\nimport B\n\npublic function FA() { FB() }\n",
        ),
        (
            "B/B.bazz",
            "namespace B\n\nimport C\n\npublic function FB() { FC() }\n",
        ),
        (
            "C/C.bazz",
            "namespace C\n\npublic function FC() { }\nfunction Use() {\n  import A\n  FA()\n}\n",
        ),
    ];
    assert_eq!(
        messages(&files),
        ["namespaces import each other in a cycle: A -> B -> C -> A"]
    );
}

#[test]
fn each_unused_name_of_a_list_is_its_own_w0002() {
    assert_eq!(
        rendered(&[
            (
                "main.bazz",
                "import Bazzulto.Geometry.{PI, Square}\nConsole.WriteLine(PI)\n"
            ),
            GEOMETRY
        ]),
        "\
warning[W0002]: `Square` is imported but never used
 --> main.bazz:1:31
  |
1 | import Bazzulto.Geometry.{PI, Square}
  |                               ^^^^^^ nothing here uses it
  |
  = help: remove `Square` from the import
"
    );
    assert_eq!(
        with_geometry("import Bazzulto.Geometry.{PI, Square}\n"),
        ["W0002", "W0002"]
    );
}

#[test]
fn a_file_that_imports_its_own_namespace_is_a_cycle_of_one() {
    let files = [(
        "Lib/Lib.bazz",
        "namespace Lib\n\nimport Lib\n\npublic function F() { }\nfunction G() { F() }\n",
    )];
    assert_eq!(
        messages(&files),
        [
            "namespaces import each other in a cycle: Lib -> Lib",
            // The own namespace comes before imports, so it is unused too.
            "the import of `Lib` is never used",
        ]
    );
}

#[test]
fn a_namespace_wins_over_a_declaration_with_the_same_path() {
    // `A.B` is a namespace, and `A` also declares `B`: `import A.B` is the
    // namespace, so `F` comes in and the class `B` does not.
    let files = [
        ("main.bazz", "import A.B\nF()\n"),
        ("A/A.bazz", "namespace A\n\npublic class B { }\n"),
        ("A/B/B.bazz", "namespace A.B\n\npublic function F() { }\n"),
    ];
    assert_eq!(codes(&files), [] as [&str; 0]);
}
