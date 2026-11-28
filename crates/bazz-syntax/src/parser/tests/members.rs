//! Tests for the declarations that hold more than fields and methods:
//! structs, enums, properties and indexers (spec chapter 6).

use super::*;

#[test]
fn a_struct_is_written_like_a_class() {
    assert_eq!(
        tree("public struct Point : IShape {\n  public x: Int\n  public y: Int\n}"),
        "(struct public Point (: IShape) (field public x:Int) (field public y:Int))"
    );
    assert_eq!(codes("abstract struct S { }"), ["E0053"]);
}

#[test]
fn an_enum_lists_its_values_then_its_methods() {
    assert_eq!(
        tree("enum Color { Red, Green, Blue }"),
        "(enum Color (Red) (Green) (Blue))"
    );
    assert_eq!(
        tree("public enum Door {\n  Open = 1,\n  Closed = 2\n\n  public function IsOpen() Bool { return this == Door.Open }\n}"),
        "(enum public Door (Open 1) (Closed 2) (function public IsOpen () Bool (block (return (== this (. Door Open))))))"
    );
}

#[test]
fn enum_values_need_commas_and_no_trailing_one() {
    assert_eq!(codes("enum Color { Red, Green, }"), ["E0050"]);
    assert_eq!(
        message("enum Color {\n  Red\n  Green\n}"),
        "expected a method, found the name `Green`"
    );
    assert_eq!(
        message("enum Empty { }"),
        "expected an enum value, found `}`"
    );
}

#[test]
fn properties_come_in_three_shapes() {
    assert_eq!(
        tree("class C {\n  public Name: String { get; private set; }\n}"),
        "(class C (property public Name:String (get) (set private)))"
    );
    assert_eq!(
        tree("class C {\n  public Area: Float {\n    get { return w * h }\n    set { w = value }\n  }\n}"),
        "(class C (property public Area:Float (get (block (return (* w h)))) (set (block (= w value)))))"
    );
    assert_eq!(
        tree("class C {\n  public static Count: Int => items.Length\n}"),
        "(class C (property public static Count:Int (=> (. items Length))))"
    );
}

#[test]
fn a_property_follows_its_rules() {
    assert_eq!(codes("class C {\n  P: Int { get; get; }\n}"), ["E0050"]);
    assert_eq!(codes("class C {\n  P: Int { get; set { } }\n}"), ["E0050"]);
    assert_eq!(codes("class C {\n  P: Int { fetch; }\n}"), ["E0050"]);
    assert_eq!(codes("class C {\n  readonly P: Int { get; }\n}"), ["E0053"]);
}

#[test]
fn an_indexer_is_this_with_a_parameter() {
    assert_eq!(
        tree("class Bag {\n  public this[index: Int]: String {\n    get { return items[index] }\n    set { items[index] = value }\n  }\n}"),
        "(class Bag (this public (index:Int) String (get (block (return (index items index)))) (set (block (= (index items index) value)))))"
    );
    assert_eq!(
        codes("class Bag {\n  public this[i: Int]: Int { get; }\n}"),
        ["E0050"]
    );
}

#[test]
fn an_interface_lists_properties_without_bodies() {
    assert_eq!(
        tree("interface IEnumerator<T> {\n  function MoveNext() Bool\n  Current: T { get; }\n}"),
        "(interface IEnumerator<T> (function MoveNext () Bool) (property Current:T (get)))"
    );
    assert_eq!(
        codes("interface ISized {\n  Size: Int { get { return 1 } }\n}"),
        ["E0050"]
    );
    assert_eq!(codes("interface ISized {\n  Size: Int => 1\n}"), ["E0050"]);
}

#[test]
fn a_type_in_parentheses_before_an_arrow_is_read_both_ways() {
    // A field of a function type keeps its `=>`.
    assert_eq!(
        tree("class C {\n  onDone: (Int) => Int\n}"),
        "(class C (field onDone:(Int) => Int))"
    );
    // A property of a tuple type: the `=>` starts its getter.
    assert_eq!(
        tree("class C {\n  public Pair: (String, Int) => (\"a\", 1)\n}"),
        "(class C (property public Pair:(String, Int) (=> (tuple (string \"a\") 1))))"
    );
}

#[test]
fn an_accessor_is_less_visible_than_its_property_e0070() {
    for ok in [
        "class C {\n  public P: Int { get; private set; }\n}",
        "class C {\n  public P: Int { get; internal set; }\n}",
        "class C {\n  internal P: Int { get; private set; }\n}",
        "class C {\n  public this[i: Int]: Int {\n    get { return i }\n    protected set { }\n  }\n}",
        "interface I1 {\n  P: Int { get; internal set; }\n}",
    ] {
        assert_eq!(codes(ok), Vec::<&str>::new(), "{ok}");
    }
    for wrong in [
        "class C {\n  P: Int { get; private set; }\n}",
        "class C {\n  public P: Int { get; public set; }\n}",
        "class C {\n  protected P: Int { get; internal set; }\n}",
        "class C {\n  internal P: Int { public get; set; }\n}",
    ] {
        assert_eq!(codes(wrong), ["E0070"], "{wrong}");
    }
    assert_eq!(
        rendered("class C {\n  P: Int { get; private set; }\n}"),
        "\
error[E0070]: `private set` is not less visible than `P`
 --> main.bazz:2:17
  |
2 |   P: Int { get; private set; }
  |                 ^^^^^^^ `P` is private
  |
  = help: an accessor's own visibility must be narrower than its property's; remove `private`, or make the property more visible
"
    );
}
