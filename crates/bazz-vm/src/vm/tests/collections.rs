//! The collections of `Bazzulto.Collections` (spec chapter 14): every
//! error with its class and message, the order of the elements, and loops
//! over a collection that changes.

use super::*;

const IMPORT: &str = "import Bazzulto.Collections\n";

fn fails(body: &str) -> (String, String, usize, usize) {
    exception_of(&format!("{IMPORT}{body}"))
}

#[test]
fn reading_a_missing_key_throws_a_key_not_found_error_that_shows_the_key() {
    let (class, message, line, column) =
        fails("var d = new Dictionary<String, Int>()\nvar n = d[\"Cy\"]\n");
    assert_eq!(class, "KeyNotFoundError");
    assert_eq!(message, "the key \"Cy\" is not in the Dictionary");
    assert_eq!((line, column), (3, 9));
}

#[test]
fn adding_a_key_twice_is_an_argument_error() {
    let (class, message, _, _) =
        fails("var d = new Dictionary<Int, Int>()\nd.Add(1, 1)\nd.Add(1, 2)\n");
    assert_eq!(class, "ArgumentError");
    assert_eq!(message, "the key 1 is already in the Dictionary");
}

#[test]
fn an_empty_queue_or_stack_throws_a_not_found_error() {
    for (call, message) in [
        ("new Queue<Int>().Dequeue()", "Dequeue() on an empty Queue"),
        ("new Queue<Int>().Peek()", "Peek() on an empty Queue"),
        ("new Stack<Int>().Pop()", "Pop() on an empty Stack"),
        ("new Stack<Int>().Peek()", "Peek() on an empty Stack"),
    ] {
        let (class, found, _, _) = fails(&format!("var x = {call}\n"));
        assert_eq!((class.as_str(), found.as_str()), ("NotFoundError", message));
    }
}

#[test]
fn the_or_null_forms_give_null_on_an_empty_collection() {
    let out = run(&format!(
        "{IMPORT}Console.WriteLine(new Queue<Int>().DequeueOrNull())\nConsole.WriteLine(new Queue<Int>().PeekOrNull())\nConsole.WriteLine(new Stack<Int>().PopOrNull())\nConsole.WriteLine(new Stack<Int>().PeekOrNull())\n"
    ));
    assert_eq!(out, "null\nnull\nnull\nnull\n");
}

#[test]
fn a_dictionary_keeps_insertion_order_and_a_replaced_key_keeps_its_place() {
    let out = run(&format!(
        "{IMPORT}var d = new Dictionary<String, Int>()\nd[\"a\"] = 1\nd[\"b\"] = 2\nd[\"a\"] = 3\nConsole.WriteLine(d)\nd.Remove(\"a\")\nd[\"a\"] = 4\nConsole.WriteLine(d)\nConsole.WriteLine(new Dictionary<Int, Int>())\n"
    ));
    assert_eq!(out, "{\"a\": 3, \"b\": 2}\n{\"b\": 2, \"a\": 4}\n{}\n");
}

#[test]
fn a_loop_sees_additions_and_removals_as_they_happen() {
    let out = run(&format!(
        "{IMPORT}var s = new Set<Int>([1, 2, 3])\nfor n in s {{\n  if n == 1 {{\n    s.Remove(2)\n    s.Add(9)\n  }}\n  Console.WriteLine(n)\n}}\n"
    ));
    assert_eq!(out, "1\n3\n9\n");
}

#[test]
fn a_loop_over_a_queue_visits_only_what_was_there_when_it_began() {
    let out = run(&format!(
        "{IMPORT}var q = new Queue<Int>([1, 2])\nfor n in q {{\n  q.Enqueue(n + 10)\n}}\nConsole.WriteLine(q)\n"
    ));
    assert_eq!(out, "[1, 2, 11, 12]\n");
}

#[test]
fn keys_are_equal_by_equals_and_a_float_key_matches_an_int_with_the_same_value() {
    let out = run(&format!(
        "{IMPORT}class Id {{\n  public n: Int\n  public new(n: Int) {{ this.n = n }}\n  public override function Equals(other: Object?) Bool {{\n    return other is Id o && o.n == n\n  }}\n  public override function HashCode() Int {{ return n }}\n}}\nvar d = new Dictionary<Id, String>()\nd[new Id(1)] = \"one\"\nConsole.WriteLine(d[new Id(1)])\nvar f = new Dictionary<Float, String>()\nf[1] = \"x\"\nConsole.WriteLine(f.ContainsKey(1.0))\nvar nan = new Dictionary<Float, Int>()\nnan[0.0 / 0.0] = 1\nConsole.WriteLine(nan.ContainsKey(0.0 / 0.0))\nConsole.WriteLine(nan.Count)\n"
    ));
    assert_eq!(out, "one\ntrue\nfalse\n1\n");
}

#[test]
fn a_null_key_is_a_key_when_the_type_is_nullable() {
    let out = run(&format!(
        "{IMPORT}var d = new Dictionary<String?, Int>()\nd[null] = 4\nd[\"a\"] = 5\nConsole.WriteLine(d[null])\nConsole.WriteLine(d.GetOrNull(\"zz\"))\nConsole.WriteLine(d.GetOrDefault(\"zz\", 7))\n"
    ));
    assert_eq!(out, "4\nnull\n7\n");
}

#[test]
fn a_set_combines_with_other_collections_in_place() {
    let out = run(&format!(
        "{IMPORT}var s = new Set<Int>([1, 2, 3, 4])\ns.ExceptWith([2])\ns.UnionWith([9, 1])\ns.IntersectWith(new Set<Int>([9, 4, 3]))\nConsole.WriteLine(s)\nConsole.WriteLine(s.ToList())\n"
    ));
    assert_eq!(out, "{3, 4, 9}\n[3, 4, 9]\n");
}

#[test]
fn many_removals_pack_the_table_without_losing_order() {
    let out = run(&format!(
        "{IMPORT}var d = new Dictionary<Int, Int>()\nfor i in 0..200 {{ d[i] = i }}\nfor i in 0..190 {{ d.Remove(i) }}\nConsole.WriteLine(d.Keys)\nConsole.WriteLine(d[195])\n"
    ));
    assert_eq!(
        out,
        "[190, 191, 192, 193, 194, 195, 196, 197, 198, 199]\n195\n"
    );
}

#[test]
fn a_collection_is_equal_only_to_itself() {
    let out = run(&format!(
        "{IMPORT}var a = new Stack<Int>()\nvar b = new Stack<Int>()\nConsole.WriteLine(a == b)\nConsole.WriteLine(a == a)\n"
    ));
    assert_eq!(out, "false\ntrue\n");
}
