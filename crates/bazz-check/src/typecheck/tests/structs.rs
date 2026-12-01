//! Structs and object initializers: what a struct may not do (E0042,
//! E0053), and `new Point { x = 1 }` (E0068), spec chapter 6.

use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const POINT: &str = "struct Point : IShape {\n  public x: Int\n  public y: Int = 0\n  public readonly id: Int = 1\n  hidden: Int = 0\n  public Sum: Int => x + y\n  public function Area() Float { return 0.0 }\n}\ninterface IShape {\n  function Area() Float\n}\n";

fn with_point(line: &str) -> Vec<&'static str> {
    script_codes(&format!("{POINT}{line}\n"))
}

#[test]
fn a_struct_has_fields_methods_properties_and_interfaces() {
    assert_eq!(
        with_point("var p = new Point { x = 0 }\np.x = 3\nvar s: IShape = p\nvar n: Int = p.Sum"),
        OK
    );
    assert_eq!(
        with_point("var same = new Point { x = 1 } == new Point { x = 1 }"),
        OK
    );
    // `x` has no initial value and no constructor sets it (spec chapter 4).
    assert_eq!(with_point("var p = new Point()"), ["E0013"]);
}

#[test]
fn a_struct_neither_inherits_nor_is_inherited_e0042() {
    assert_eq!(
        script_codes("class Base { }\nstruct S : Base { }\n"),
        ["E0042"]
    );
    assert_eq!(script_codes("struct S { }\nclass C : S { }\n"), ["E0042"]);
    assert_eq!(
        script_codes("struct S { }\ninterface I1 : S { }\n"),
        ["W0006", "E0042"]
    );
    assert_eq!(
        script_codes("struct S {\n  protected n: Int\n}\n"),
        ["E0053"]
    );
    assert_eq!(
        script_codes("struct S {\n  public abstract function F()\n}\n"),
        ["E0053"]
    );
}

#[test]
fn an_object_initializer_sets_the_fields_it_lists() {
    assert_eq!(with_point("var p = new Point { x = 1, y = 2 }"), OK);
    assert_eq!(with_point("var p = new Point { x = 1, z = 2 }"), ["E0010"]);
    assert_eq!(with_point("var p = new Point { x = \"one\" }"), ["E0043"]);
    assert_eq!(with_point("var p = new Point { x = 1, x = 2 }"), ["E0018"]);
    assert_eq!(with_point("var p = new Point { x = 1, id = 2 }"), ["E0014"]);
    assert_eq!(
        with_point("var p = new Point { x = 1, hidden = 2 }"),
        ["E0021"]
    );
    assert_eq!(
        with_point("var p = new Point { x = 1, Sum = 2 }"),
        ["E0049"]
    );
}

#[test]
fn an_object_initializer_works_on_classes_too() {
    let circle = "class Circle {\n  public radius: Float\n  public label: String = \"circle\"\n}\n";
    assert_eq!(
        script_codes(&format!("{circle}var c = new Circle {{ radius = 2.0 }}\n")),
        OK
    );
    assert_eq!(
        script_codes("abstract class Shape { }\nvar s = new Shape { }\n"),
        ["E0047"]
    );
    assert_eq!(
        script_codes("class P {\n  public new(x: Int) { }\n}\nvar p = new P { }\n"),
        ["E0044"]
    );
    assert_eq!(
        script_codes("enum Color { Red }\nvar c = new Color { }\n"),
        ["E0047"]
    );
}

#[test]
fn a_field_that_gets_no_value_is_e0068() {
    let set_by_constructor =
        "class Box {\n  size: Int\n  public label: String\n  public new() { this.size = 1 }\n}\n";
    assert_eq!(
        script_codes(&format!(
            "{set_by_constructor}var b = new Box {{ label = \"a\" }}\n"
        )),
        OK
    );
    assert_eq!(
        script_codes(&format!("{set_by_constructor}var b = new Box {{ }}\n")),
        ["E0068"]
    );
    let bare = "class Box {\n  size: Int\n  public label: String\n  public new() { size = 1 }\n}\nvar b = new Box { }\n";
    assert_eq!(script_codes(bare), ["E0068"]);
    assert_eq!(with_point("var p = new Point { y = 2 }"), ["E0068"]);
    let source = "class Circle {\n  public radius: Float\n  public color: String\n}\nvar c = new Circle { }\n";
    assert_eq!(
        rendered(&[("main.bazz", source)]),
        "\
error[E0068]: `new Circle { ... }` leaves `radius` and `color` without a value
 --> main.bazz:5:13
  |
5 | var c = new Circle { }
  |             ^^^^^^ they have no initial value, and the constructor does not set them
  |
  = help: list it, as in `new Circle { radius = ... }`, or give it a value where it is declared
"
    );
}
