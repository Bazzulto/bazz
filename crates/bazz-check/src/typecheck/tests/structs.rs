//! Structs and object initializers: what a struct may not do (E0042,
//! E0053), and `new Point { x = 1 }` (E0067), spec chapter 6.

use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const POINT: &str = "struct Point : IShape {\n  public x: Int\n  public y: Int = 0\n  public readonly id: Int = 1\n  hidden: Int = 0\n  public Sum: Int => x + y\n  public function Area() Float { return 0.0 }\n}\ninterface IShape {\n  function Area() Float\n}\n";

fn with_point(line: &str) -> Vec<&'static str> {
    script_codes(&format!("{POINT}{line}\n"))
}

#[test]
fn a_struct_has_fields_methods_properties_and_interfaces() {
    assert_eq!(
        with_point("var p = new Point()\np.x = 3\nvar s: IShape = p\nvar n: Int = p.Sum"),
        OK
    );
    assert_eq!(with_point("var same = new Point() == new Point()"), OK);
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
    assert_eq!(with_point("var p = new Point { id = 2 }"), ["E0014"]);
    assert_eq!(with_point("var p = new Point { hidden = 2 }"), ["E0021"]);
    assert_eq!(with_point("var p = new Point { Sum = 2 }"), ["E0049"]);
}

#[test]
fn an_object_initializer_needs_a_struct_e0067() {
    let source = "class Box {\n  public size: Int = 0\n}\nvar b = new Box { size = 2 }\n";
    assert_eq!(script_codes(source), ["E0067"]);
    assert_eq!(
        rendered(&[("main.bazz", source)]),
        "\
error[E0067]: an object initializer needs a struct
 --> main.bazz:4:13
  |
4 | var b = new Box { size = 2 }
  |             ^^^ `Box` is not a struct
  |
  = help: call a constructor, `new Box(...)`, and set the fields after it
"
    );
}
