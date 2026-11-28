//! Whole programs of several files, in the spirit of spec chapter 11: a
//! correct one must check without a word, and a broken one must report
//! every module mistake, each once.

use super::*;

/// The project of spec chapter 11: a namespace in two files, a second
/// namespace with a selective import, and `main.bazz` using both.
const SHAPES: &[(&str, &str)] = &[
    (
        "main.bazz",
        "import Workshop.Shapes
import Workshop.Geometry as Geo

var c = new Circle(1.5)
Console.WriteLine(\"{c.Describe()} {Geo.Square(2.0)}\")
",
    ),
    (
        "Shapes/Shape.bazz",
        "namespace Workshop.Shapes

public abstract class Shape {
  protected readonly label: String

  protected new(label: String) {
    this.label = label
  }

  public abstract function Area() Float

  public function Describe() String {
    return \"{label} with area {Area()}\"
  }
}
",
    ),
    (
        "Shapes/Circle.bazz",
        "namespace Workshop.Shapes

import Workshop.Geometry.{PI, Square}

public class Circle : Shape {
  readonly radius: Float

  public new(radius: Float) {
    base(\"circle\")
    this.radius = radius
  }

  public override function Area() Float {
    return PI * Square(radius)
  }
}
",
    ),
    (
        "Geometry/Math.bazz",
        "namespace Workshop.Geometry

public const PI = 3.14159

public function Square(x: Float) Float {
  return x * x
}
",
    ),
];

#[test]
fn the_shapes_project_checks_cleanly() {
    assert_eq!(rendered(SHAPES), "");
}

#[test]
fn names_in_the_shapes_project_lead_to_their_declarations() {
    let result = run(SHAPES);
    let circle = resolved(&result, 0, "Circle", 0).expect("Circle is resolved");
    assert_eq!(
        declared_on(&result, circle),
        ("Shapes/Circle.bazz".into(), 5)
    );
    // `Shape` in `Circle : Shape` is in another file of the same namespace.
    let shape = resolved(&result, 2, "Shape", 1).expect("Shape is resolved");
    assert_eq!(declared_on(&result, shape), ("Shapes/Shape.bazz".into(), 3));
    let square = resolved(&result, 2, "Square", 1).expect("Square is resolved");
    assert_eq!(
        declared_on(&result, square),
        ("Geometry/Math.bazz".into(), 5)
    );
    // `label` in Describe is the field, found as a member of the class.
    let label = resolved(&result, 1, "label", 4).expect("label is resolved");
    assert_eq!(declared_on(&result, label), ("Shapes/Shape.bazz".into(), 4));
}

/// The visibility example of spec chapter 11: a top-level function of the
/// namespace reads an internal field, and main.bazz reads a public one.
#[test]
fn the_store_example_checks_cleanly() {
    let files = [
        (
            "Store/Inventory.bazz",
            "namespace Workshop.Store

public class Inventory {
  items: List<String>
  protected label: String
  internal count: Int
  public readonly owner: String
}

function Report(inv: Inventory) String {
  return \"{inv.owner} has {inv.count} items\"
}
",
        ),
        (
            "main.bazz",
            "import Workshop.Store.Inventory\n\nfunction Owner(inv: Inventory) String { return inv.owner }\n",
        ),
    ];
    assert_eq!(rendered(&files), "");
}

/// One broken project with a mistake of every module rule, reported in
/// file order, then line order.
#[test]
fn a_broken_project_reports_every_module_mistake() {
    let files = [
        (
            "main.bazz",
            "import Workshop.Net
import Workshop.Files
import Workshop.Unused

var s = new Stream()
var t = Hidden()
",
        ),
        (
            "Net/Stream.bazz",
            "namespace Workshop.Net\n\nimport Workshop.Files\n\npublic class Stream { }\n\nfunction Hidden() { }\n",
        ),
        (
            "Files/Stream.bazz",
            "namespace Workshop.Files\n\nimport Workshop.Net\n\npublic class Stream { }\n",
        ),
        (
            "Unused/Thing.bazz",
            "namespace Workshop.Unused\n\npublic function Thing() { }\n",
        ),
        ("Misc/Tools.bazz", "namespace Workshop.Utils\n"),
        ("Loose.bazz", "function Alone() { }\n"),
    ];
    assert_eq!(
        codes(&files),
        // main.bazz: an unused import, an ambiguous name, an internal one.
        // Net and Files: two imports nothing uses, and a cycle.
        ["W0002", "E0022", "E0021", "W0002", "E0023", "W0002", "W0001", "W0004"]
    );
}
