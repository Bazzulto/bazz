//! Tests for declarations: files, functions, classes, generics, the
//! namespace line (E0051) and modifiers (E0053).

use super::*;

// ----- Declarations -----

#[test]
fn a_file_with_a_namespace() {
    assert_eq!(
        tree("namespace Bazzulto.Shapes\n\nimport Bazzulto.Geometry\n\npublic class Circle : Shape { }"),
        "(namespace Bazzulto.Shapes)\n(import Bazzulto.Geometry)\n(class public Circle (: Shape))"
    );
}

#[test]
fn functions_and_their_return_types() {
    assert_eq!(
        tree("function Log(msg: String) { }"),
        "(function Log (msg:String) (block))"
    );
    assert_eq!(
        tree("function Area() Float { }"),
        "(function Area () Float (block))"
    );
    assert_eq!(
        tree("function MakeCounter() () => Int { }"),
        "(function MakeCounter () () => Int (block))"
    );
    assert_eq!(
        tree("function Twice(f: (Int) => Int, x: Int) Int { }"),
        "(function Twice (f:(Int) => Int x:Int) Int (block))"
    );
    assert_eq!(
        tree("public function Find() String? { }"),
        "(function public Find () String? (block))"
    );
}

#[test]
fn a_class_with_every_kind_of_member() {
    let source = "\
public abstract class Shape : Base, IDescribable {
  public readonly label: String
  count: Int = 0
  public static readonly DEFAULT: String = \"x\"
  const SIDES = 4

  protected new(label: String) {
    this.label = label
  }

  public abstract function Area() Float
  public override function Describe() String { return label }
  public static function Largest(list: List<Shape>) Shape { return list[0] }
}";
    assert_eq!(
        tree(source),
        "(class public abstract Shape (: Base IDescribable) \
         (field public readonly label:String) \
         (field count:Int 0) \
         (field public static readonly DEFAULT:String (string \"x\")) \
         (const SIDES 4) \
         (new protected (label:String) (block (= (. this label) label))) \
         (function public abstract Area () Float) \
         (function public override Describe () String (block (return label))) \
         (function public static Largest (list:List<Shape>) Shape (block (return (index list 0)))))"
    );
}

#[test]
fn a_constructor_that_can_throw() {
    assert_eq!(
        tree("class File {\n  public new(path: String) throws {\n    base(path)\n  }\n}"),
        "(class File (new public (path:String) throws (block (call base path))))"
    );
}

#[test]
fn a_constructor_has_no_result() {
    // The type is read and dropped, so the body still parses.
    let source = "class File {\n  public new(path: String) Error {\n    base(path)\n  }\n}";
    assert_eq!(codes(source), vec!["E0050"]);
    assert_eq!(
        tree_anyway(source),
        "(class File (new public (path:String) (block (call base path))))"
    );
}

#[test]
fn an_interface_may_declare_a_static_method() {
    assert_eq!(
        tree("interface IParsable<T> {\n  static function Parse(text: String) T throws\n}"),
        "(interface IParsable<T> (function static Parse (text:String) T throws))"
    );
}

#[test]
fn every_visibility() {
    assert_eq!(
        tree("class C {\n  private a: Int\n  protected b: Int\n  internal c: Int\n  public d: Int\n}"),
        "(class C (field private a:Int) (field protected b:Int) (field internal c:Int) (field public d:Int))"
    );
}

#[test]
fn constants_may_have_a_type() {
    assert_eq!(tree("const MAX: Int = 3"), "(const MAX:Int 3)");
    assert_eq!(
        tree("class C {\n  public const RATIO: Float = 1\n}"),
        "(class C (const public RATIO:Float 1))"
    );
}

#[test]
fn a_trailing_comma_in_a_declaration_is_an_error() {
    for source in [
        "function Add<T,>(a: T) { }",
        "function Add(a: Int, b: Int,) { }",
        "function F<T>() where T : A, B, { }",
        "class C : A, B, { }",
        "import Bazzulto.Geometry.{PI, Square,}",
    ] {
        assert_eq!(codes(source), vec!["E0050"], "{source}");
        assert_eq!(
            message(source),
            "unexpected `,` at the end of the list",
            "{source}"
        );
    }
    // The comma is reported, and the rest reads as if it were not there.
    assert_eq!(tree_anyway("class C : A, B, { }"), "(class C (: A B))");
}

#[test]
fn an_interface_extends_other_interfaces() {
    assert_eq!(
        tree("interface Shape : IDescribable, IComparable<Shape> {\n  function Area() Float\n}"),
        "(interface Shape (: IDescribable IComparable<Shape>) (function Area () Float))"
    );
}

// ----- Generic declarations -----

#[test]
fn generic_declarations() {
    assert_eq!(
        tree("function Max<T>(a: T, b: T) T where T : IComparable<T> { }"),
        "(function Max<T> (a:T b:T) T (where T IComparable<T>) (block))"
    );
    assert_eq!(
        tree("class Pair<TFirst, TSecond> { }"),
        "(class Pair<TFirst, TSecond>)"
    );
    assert_eq!(
        tree("interface IComparable<T> {\n  function CompareTo(other: T) Int\n}"),
        "(interface IComparable<T> (function CompareTo (other:T) Int))"
    );
}

#[test]
fn a_generic_interface_with_constraints() {
    assert_eq!(
        tree(
            "interface Sorted<T> : IDescribable where T : IComparable<T> {\n  function First() T\n}"
        ),
        "(interface Sorted<T> (: IDescribable) (where T IComparable<T>) (function First () T))"
    );
}

#[test]
fn a_generic_class_with_constraints() {
    assert_eq!(
        tree("class SortedList<T> where T : IComparable<T> { }"),
        "(class SortedList<T> (where T IComparable<T>))"
    );
    assert_eq!(
        tree("public class Index<TKey, TValue> : Base where TKey : Hashable where TValue : IDescribable { }"),
        "(class public Index<TKey, TValue> (: Base) (where TKey Hashable) (where TValue IDescribable))"
    );
}

#[test]
fn several_constraints_and_several_wheres() {
    assert_eq!(
        tree("function Show<T>(item: T) String where T : IHasArea, IDescribable { }"),
        "(function Show<T> (item:T) String (where T IHasArea IDescribable) (block))"
    );
    assert_eq!(
        tree("function Pick<K, V>(k: K, v: V) where K : A where V : B { }"),
        "(function Pick<K, V> (k:K v:V) (where K A) (where V B) (block))"
    );
}

// ----- The namespace line (E0051) -----

#[test]
fn the_namespace_line_must_come_first() {
    assert_eq!(
        rendered("import A\nnamespace B"),
        "\
error[E0051]: the `namespace` line must come before any other code
 --> main.bazz:2:1
  |
2 | namespace B
  | ^^^^^^^^^^^ this comes after other code
  |
  = help: a file has one `namespace` line, at the top; move it there or remove it
"
    );
    assert_eq!(codes("namespace A\nnamespace B"), vec!["E0051"]);
    // The first one is kept; the rest of the file parses normally.
    assert_eq!(
        tree_anyway("namespace A\nnamespace B\nvar x = 1"),
        "(namespace A)\n(var x 1)"
    );
}

// ----- Imports first (E0054) -----

#[test]
fn imports_come_before_other_code() {
    assert_eq!(
        rendered("import A\nvar x = 1\nimport B"),
        "\
error[E0054]: an import comes after other code
 --> main.bazz:3:1
  |
3 | import B
  | ^^^^^^^^ the code starts on line 2
  |
  = help: move it up, next to the other imports at the top of the file; or, to use it in one place, put it inside that block
"
    );
    // A declaration is code too, and the import is still kept in the tree.
    assert_eq!(
        tree_anyway("namespace N\nfunction F() { }\nimport B"),
        "(namespace N)\n(function F () (block))\n(import B)"
    );
    assert_eq!(codes("const MAX = 1\nimport B"), vec!["E0054"]);
    // After the namespace line, before the code: the right place.
    assert_eq!(
        tree("namespace N\nimport A\nimport B\nvar x = 1"),
        "(namespace N)\n(import A)\n(import B)\n(var x 1)"
    );
}

#[test]
fn a_scoped_import_may_come_anywhere_in_its_block() {
    assert_eq!(
        tree("var x = 1\nfunction F() {\n  Console.WriteLine(1)\n  import A\n}"),
        "(var x 1)\n(function F () (block (call (. Console WriteLine) 1) (import A)))"
    );
}

// ----- Modifiers (E0053, W0007) -----

#[test]
fn a_modifier_that_does_not_apply() {
    assert_eq!(
        rendered("class C {\n  readonly function F() { }\n}"),
        "\
error[E0053]: `readonly` does not apply to a method
 --> main.bazz:2:3
  |
2 |   readonly function F() { }
  |   ^^^^^^^^ only fields can be readonly
  |
  = help: remove `readonly`
"
    );
    for source in [
        "static class C { }",
        "override function F() { }",
        "abstract interface I { }",
        "class C {\n  override x: Int\n}",
        "class C {\n  static new() { }\n}",
        "interface I {\n  private function F()\n}",
        "interface I {\n  protected function F()\n}",
        "interface I {\n  static Count: Int { get; }\n}",
        "public var x = 1",
        "function F() {\n  public var x = 1\n}",
    ] {
        assert_eq!(codes(source), vec!["E0053"], "{source}");
    }
}

#[test]
fn a_repeated_modifier_or_a_second_visibility() {
    assert_eq!(
        message("class C {\n  static static x: Int\n}"),
        "`static` is written twice"
    );
    assert_eq!(
        message("public private class C { }"),
        "`public` and `private` are both written here"
    );
}

#[test]
fn modifier_checks_left_to_the_checker_still_parse() {
    // `protected` at the top level is E0024 and a static field that is not
    // readonly is E0039: both are the checker's, so they parse.
    assert_eq!(
        tree("protected function Helper() { }"),
        "(function protected Helper () (block))"
    );
    assert_eq!(
        tree("class C {\n  static hits: Int = 0\n}"),
        "(class C (field static hits:Int 0))"
    );
}

#[test]
fn modifiers_in_another_order_are_a_warning() {
    assert_eq!(
        rendered("class C {\n  readonly static public x: Int\n}"),
        "\
warning[W0007]: the modifiers are not in the usual order
 --> main.bazz:2:3
  |
2 |   readonly static public x: Int
  |   ^^^^^^^^^^^^^^^^^^^^^^ the order is visibility, static, abstract, override, readonly
  |
  = help: write `public static readonly`
"
    );
    // The warning does not change what the declaration means.
    assert_eq!(
        tree_anyway("class C {\n  readonly static public x: Int\n}"),
        "(class C (field public static readonly x:Int))"
    );
    assert_eq!(
        codes("class C {\n  override public function F() { }\n}"),
        vec!["W0007"]
    );
    // The usual order needs no comment.
    assert_eq!(
        tree("class C {\n  public static readonly x: Int\n  protected abstract function F()\n}"),
        "(class C (field public static readonly x:Int) (function protected abstract F ()))"
    );
    // A repeated word stays an error, and is left out of the suggestion.
    assert_eq!(
        codes("class C {\n  static static public x: Int\n}"),
        vec!["W0007", "E0053"]
    );
}

#[test]
fn interface_methods_are_public_or_internal() {
    assert_eq!(
        tree("public interface I {\n  function F()\n  internal function G()\n}"),
        "(interface public I (function F ()) (function internal G ()))"
    );
    assert_eq!(
        rendered("interface I {\n  public function F()\n}"),
        "\
warning[W0008]: `public` on an interface method is redundant
 --> main.bazz:2:3
  |
2 |   public function F()
  |   ^^^^^^ interface methods are already public
  |
  = help: remove `public`
"
    );
    assert_eq!(
        message("interface I {\n  private function F()\n}"),
        "`private` does not apply to an interface method"
    );
}

#[test]
fn internal_on_a_method_of_an_internal_interface_is_redundant() {
    assert_eq!(
        rendered("interface Store {\n  internal function Compact()\n}"),
        "\
warning[W0009]: `internal` on a method of an internal interface is redundant
 --> main.bazz:2:3
  |
2 |   internal function Compact()
  |   ^^^^^^^^ the interface is already visible only in its namespace
  |
  = help: remove `internal`, or make the interface `public`
"
    );
    // `internal` on the interface says the same; that word is the
    // checker's W0003.
    assert_eq!(
        codes("internal interface I {\n  internal function F()\n}"),
        vec!["W0009"]
    );
}

#[test]
fn params_marks_the_last_parameter_and_stays_a_valid_name() {
    assert_eq!(
        tree("function Sum(label: String, params xs: List<Int>) { }"),
        "(function Sum (label:String params xs:List<Int>) (block))"
    );
    // `params` followed by `:` is a parameter called `params`.
    assert_eq!(
        tree("function F(params: Int) { }"),
        "(function F (params:Int) (block))"
    );
    assert_eq!(
        codes("function F(params xs: List<Int>, y: Int) { }"),
        vec!["E0053"]
    );
}
