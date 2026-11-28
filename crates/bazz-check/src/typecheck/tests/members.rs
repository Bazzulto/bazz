//! The members of values: fields, methods, the library, `this`, `base`,
//! static members and visibility (spec chapters 5, 6 and 11).

use super::type_of;
use crate::tests::{codes, rendered, script_codes};

const OK: [&str; 0] = [];

const SHAPES: &str = "abstract class Shape {
  public readonly label: String
  protected new(label: String) { this.label = label }
  public abstract function Area() Float
  public function Describe() String { return \"{label}: {Area().Round(2)}\" }
  public static function Largest(list: List<Shape>) Shape { return list[0] }
}
class Circle : Shape {
  readonly radius: Float
  public new(radius: Float) {
    base(\"circle\")
    this.radius = radius
  }
  public override function Area() Float { return 3.14159 * radius * radius }
  public override function Describe() String { return base.Describe() + \"!\" }
}
";

fn with_shapes(script: &str) -> Vec<&'static str> {
    script_codes(&format!("{SHAPES}{script}"))
}

#[test]
fn members_are_found_in_the_class_and_its_bases() {
    assert_eq!(with_shapes("var c = new Circle(1.5)\nvar s: String = c.label + c.Describe()\nvar a: Float = c.Area()\n"), OK);
    assert_eq!(
        with_shapes("var c = new Circle(1.5)\nConsole.WriteLine(c.Volume)\n"),
        ["E0010"]
    );
}

#[test]
fn a_private_member_is_e0021_from_outside() {
    assert_eq!(
        with_shapes("var c = new Circle(1.5)\nConsole.WriteLine(c.radius)\n"),
        ["E0021"]
    );
}

#[test]
fn static_members_belong_to_the_class_e0048() {
    assert_eq!(
        with_shapes("var big = Shape.Largest([new Circle(1.0)])\n"),
        OK
    );
    assert_eq!(
        with_shapes("var c = new Circle(1.0)\nvar big = c.Largest([c])\n"),
        ["E0048"]
    );
    assert_eq!(with_shapes("var a = Shape.Area()\n"), ["E0048"]);
    assert_eq!(script_codes("Console.WriteLine(this)\n"), ["E0048"]);
    let static_method = "class C {\n  n: Int\n  public static function F() Int { return n }\n}\n";
    assert_eq!(script_codes(static_method), ["E0048"]);
}

#[test]
fn base_reaches_the_base_class_from_a_derived_one() {
    assert_eq!(script_codes("base(\"x\")\n"), ["E0048"]);
    assert_eq!(
        script_codes("class C {\n  public function F() { base.F() }\n}\n"),
        ["E0048"]
    );
}

#[test]
fn the_library_members_have_their_types() {
    let source = "var w = \"a,b\".Split(\",\")\nvar u = \"a\".Upper().Length\nvar r = 3.14159.Round(2)\nvar t = 2.9.ToInt()\nvar m = new Error(\"x\").Message\n";
    assert_eq!(type_of(source, "\"a,b\".Split(\",\")"), "List<String>");
    assert_eq!(type_of(source, "\"a\".Upper().Length"), "Int");
    assert_eq!(type_of(source, "3.14159.Round(2)"), "Float");
    assert_eq!(type_of(source, "2.9.ToInt()"), "Int");
    assert_eq!(type_of(source, "new Error(\"x\").Message"), "String");
}

#[test]
fn the_list_methods_take_lambdas() {
    let source = "var nums = [1, 2, 3]\nvar a = nums.Filter(n => n % 2 == 0)\nvar b = nums.Reduce(0, (acc, n) => acc + n)\nvar c = nums.Count(n => n > 1)\nvar d = nums.FirstOrNull()\nvar e = nums.Map(n => \"{n}\").Join(\", \")\nnums.ForEach(n => Console.WriteLine(n))\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        type_of(source, "nums.Reduce(0, (acc, n) => acc + n)"),
        "Int"
    );
    assert_eq!(type_of(source, "nums.FirstOrNull()"), "Int?");
    assert_eq!(script_codes("var w = [\"a\"].Sum()\n"), ["E0043"]);
    assert_eq!(script_codes("var n = [1].Filter(n => n)\n"), ["E0043"]);
}

#[test]
fn a_member_of_a_generic_class_is_seen_with_its_arguments() {
    let source = "class Box<T> {\n  value: T\n  public new(value: T) { this.value = value }\n  public function Get() T { return value }\n}\nvar n = new Box<Int>(42).Get() + 1\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "new Box<Int>(42).Get() + 1"), "Int");
}

#[test]
fn a_member_of_a_namespace_is_reached_through_its_import() {
    let files = [
        ("main.bazz", "import Workshop.Geometry as Geo\nvar a: Float = Geo.Square(Geo.PI)\n"),
        ("Geometry/Math.bazz", "namespace Workshop.Geometry\n\npublic const PI = 3.14159\npublic function Square(x: Float) Float { return x * x }\n"),
    ];
    assert_eq!(codes(&files), OK);
}

#[test]
fn a_type_parameter_offers_only_what_its_constraints_promise_e0035() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            "function Twice<T>(x: T) T {\n  return x.Double()\n}\n"
        )]),
        "\
error[E0035]: `Double` is not available on `T`
 --> main.bazz:2:12
  |
2 |   return x.Double()
  |            ^^^^^^ `T` has no constraint that provides `Double`
  |
  = help: add `where T : I` to Twice, where `I` is an interface that declares `Double()`
"
    );
    let constrained = "interface IHasArea {\n  function Area() Float\n}\nfunction Larger<T>(a: T, b: T) T where T : IHasArea {\n  if a.Area() >= b.Area() { return a }\n  return b\n}\n";
    assert_eq!(script_codes(constrained), OK);
}
