//! Properties and indexers: their types, their accessors, and what may
//! assign them (spec chapter 6).

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const PERSON: &str = "class Person {\n  public Name: String { get; private set; }\n  public Age: Int { get; set; }\n  public Born: Int { get; }\n  w: Float = 2.0\n  public Area: Float {\n    get { return w * w }\n    set { w = value }\n  }\n  public Initial: Char => Name[0]\n  public new(name: String) {\n    Name = name\n    Age = 0\n    Born = 2000\n  }\n  public function Rename(name: String) { Name = name }\n}\n";

fn with_person(line: &str) -> Vec<&'static str> {
    script_codes(&format!("{PERSON}var p = new Person(\"Ana\")\n{line}\n"))
}

#[test]
fn a_property_is_read_like_a_field() {
    assert_eq!(
        with_person("var n: String = p.Name\nvar a: Float = p.Area\nvar c: Char = p.Initial"),
        OK
    );
    let source = format!("{PERSON}var p = new Person(\"Ana\")\nvar i = p.Initial\n");
    assert_eq!(type_of(&source, "p.Initial"), "Char");
}

#[test]
fn a_property_is_assigned_through_a_set_it_can_see() {
    assert_eq!(with_person("p.Age = 31\np.Area = 4.0"), OK);
    assert_eq!(with_person("p.Name = \"Bo\""), ["E0021"]);
    assert_eq!(with_person("p.Born = 1990"), ["E0049"]);
    assert_eq!(with_person("p.Initial = 'x'"), ["E0049"]);
    assert_eq!(with_person("p.Age = \"old\""), ["E0043"]);
    assert_eq!(
        rendered(&[(
            "main.bazz",
            &format!("{PERSON}var p = new Person(\"Ana\")\np.Name = \"Bo\"\n")
        )]),
        "\
error[E0021]: the `set` of `Name` is private to Person
  --> main.bazz:19:3
   |
19 | p.Name = \"Bo\"
   |   ^^^^ it can be read here, but not assigned
   |
   = help: assign it inside Person, or make the `set` public
"
    );
}

#[test]
fn accessors_are_checked_like_bodies() {
    assert_eq!(
        script_codes("class C {\n  public P: Int { get { return \"x\" } }\n}\n"),
        ["E0043"]
    );
    assert_eq!(
        script_codes("class C {\n  public P: Int => 1.5\n}\n"),
        ["E0032"]
    );
    assert_eq!(
        script_codes("class C {\n  n: Int = 0\n  public P: Int {\n    get { return n }\n    set { n = value + 1 }\n  }\n}\n"),
        OK
    );
    assert_eq!(
        script_codes("class C {\n  public static Count: Int { get; set; }\n}\n"),
        ["E0039"]
    );
}

#[test]
fn an_indexer_makes_c_of_i_work() {
    let bag = "class Bag<T> {\n  items: List<T>\n  public new(items: List<T>) { this.items = items }\n  public this[index: Int]: T {\n    get { return items[index] }\n    set { items[index] = value }\n  }\n}\nclass Frozen {\n  public this[key: String]: Int => key.Length\n}\n";
    let source = format!("{bag}var b = new Bag<String>([\"a\"])\nvar s = b[0]\nb[0] = \"z\"\nvar f = new Frozen()\nvar n: Int = f[\"key\"]\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "b[0]"), "String");
    assert_eq!(
        script_codes(&format!(
            "{bag}var b = new Bag<String>([\"a\"])\nvar s = b[\"x\"]\n"
        )),
        ["E0043"]
    );
    assert_eq!(
        script_codes(&format!("{bag}var f = new Frozen()\nf[\"k\"] = 1\n")),
        ["E0049"]
    );
    assert_eq!(
        script_codes("class Plain { }\nvar p = new Plain()\nvar x = p[0]\n"),
        ["E0045"]
    );
}

#[test]
fn an_interface_property_is_implemented_with_its_type_and_accessors() {
    let interface = "interface INamed {\n  Name: String { get; set; }\n}\n";
    assert_eq!(
        script_codes(&format!(
            "{interface}class A : INamed {{\n  public Name: String {{ get; set; }}\n}}\n"
        )),
        OK
    );
    assert_eq!(
        script_codes(&format!(
            "{interface}class A : INamed {{\n  public Name: String => \"a\"\n}}\n"
        )),
        ["E0057"]
    );
    assert_eq!(
        script_codes(&format!(
            "{interface}class A : INamed {{\n  public Name: Int {{ get; set; }}\n}}\n"
        )),
        ["E0057"]
    );
    assert_eq!(
        script_codes(&format!(
            "{interface}class A : INamed {{\n  Name: String {{ get; set; }}\n}}\n"
        )),
        ["E0058"]
    );
}
