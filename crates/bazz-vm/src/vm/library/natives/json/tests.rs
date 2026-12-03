//! `Bazzulto.Text.Json` end to end: reading, every reason of a syntax
//! error with its line and column, the getters and their messages,
//! building, and writing (spec chapter 26).

use bazz_check::{check, SourceFile, MAIN};

use crate::heap::Heap;
use crate::vm::{run_keeping_heap, Options};

fn run(source: &str) -> String {
    let source = format!("import Bazzulto.Text.Json\nimport Bazzulto.Collections\n{source}");
    let mut result = check(&[SourceFile {
        path: MAIN.to_string(),
        source,
    }]);
    let errors: Vec<String> = result
        .diagnostics
        .iter()
        .map(|found| found.diagnostic.message.clone())
        .collect();
    assert!(!result.has_errors(), "the program has errors: {errors:?}");
    let mut out = Vec::new();
    let (outcome, _) = run_keeping_heap(
        &mut result.program,
        &result.files,
        &mut out,
        Options::default(),
        Heap::new(),
        Vec::new(),
    );
    assert!(outcome.is_ok(), "the program failed");
    String::from_utf8(out).expect("UTF-8 output")
}

/// The message `Parse` of `json` (a Bazz string literal body) throws.
fn parse_error(json: &str) -> String {
    let out = run(&format!(
        "var node, err = try JsonNode.Parse(\"{json}\")\nif err != null {{ Console.WriteLine(err.Message) }}\n"
    ));
    out.trim_end_matches('\n').to_string()
}

/// What the catch of `class` shows for the statements `body`.
fn thrown(class: &str, body: &str) -> String {
    let out = run(&format!(
        "try {{\n{body}\n}} catch (e: {class}) {{\n  Console.WriteLine(e.Message)\n}}\n"
    ));
    out.trim_end_matches('\n').to_string()
}

#[test]
fn a_text_is_read_and_written_back() {
    let out = run(r#"
var doc = (try JsonNode.Parse(" \{ \"b\" : [1, 2.5, -0, 1e2, true, false, null, \"x\"], \"a\": \{}, \"c\": [] } ")).OrThrow("bad")
Console.WriteLine(doc)
Console.WriteLine(doc.Get("b").Get(0).IsInt)
Console.WriteLine(doc.Get("b").Get(1).IsInt)
Console.WriteLine(doc.Get("b").Get(2))
Console.WriteLine(doc.Get("b").Get(3))
Console.WriteLine(doc.AsObject().Keys)
Console.WriteLine((try JsonNode.Parse(doc.ToString())).OrThrow("again").ToString() == doc.ToString())
"#);
    assert_eq!(
        out,
        "{\"b\":[1,2.5,0,100.0,true,false,null,\"x\"],\"a\":{},\"c\":[]}\ntrue\nfalse\n0\n100.0\n[\"b\", \"a\", \"c\"]\ntrue\n"
    );
}

#[test]
fn numbers_are_ints_when_they_fit_and_floats_otherwise() {
    let out = run(r#"
var doc = (try JsonNode.Parse("[9223372036854775807, 9223372036854775808, -9223372036854775808, 12345678901234567890, 0.5e1]")).OrThrow("bad")
for n in doc.AsArray() { Console.WriteLine("{n.IsInt} {n}") }
"#);
    assert_eq!(
        out,
        "true 9223372036854775807\nfalse 9223372036854776000.0\ntrue -9223372036854775808\nfalse 12345678901234567000.0\nfalse 5.0\n"
    );
}

#[test]
fn every_reason_of_a_syntax_error_has_its_position() {
    let cases: [(&str, &str); 20] = [
        ("", "the text is empty at line 1, column 1"),
        ("  \\n ", "the text is empty at line 2, column 2"),
        (
            "[1,",
            "expected a value, found the end of the text at line 1, column 4",
        ),
        ("[1, 2,]", "expected a value, found `]` at line 1, column 7"),
        (
            "[1 2]",
            "expected a `,` or `]`, found `2` at line 1, column 4",
        ),
        (
            "\\{\\\"a\\\": 1 \\\"b\\\": 2}",
            "expected a `,` or `}`, found `\"` at line 1, column 9",
        ),
        (
            "\\{1: 2}",
            "expected a string key, found `1` at line 1, column 2",
        ),
        (
            "\\{\\\"a\\\" 1}",
            "expected a `:`, found `1` at line 1, column 6",
        ),
        ("[\\\"abc", "the string is not closed at line 1, column 6"),
        (
            "[\\\"a\\tb\\\"]",
            "a `\\u0009` in a string must be written as an escape at line 1, column 4",
        ),
        (
            "[\\\"\\\\x\\\"]",
            "\\x is not an escape at line 1, column 3",
        ),
        (
            "[\\\"\\\\u12G4\\\"]",
            "a \\u escape needs four hex digits at line 1, column 7",
        ),
        (
            "[\\\"\\\\uD83D\\\"]",
            "the surrogate \\uD83D needs a low surrogate after it at line 1, column 3",
        ),
        (
            "[\\\"\\\\uDE00\\\"]",
            "the surrogate \\uDE00 has no high surrogate before it at line 1, column 3",
        ),
        (
            "[01]",
            "a number cannot have a leading zero at line 1, column 3",
        ),
        (
            "[1e999]",
            "the number 1e999 is too large at line 1, column 2",
        ),
        (
            "\\{\\\"a\\\": 1,\\n \\\"a\\\": 2}",
            "the key \"a\" appears twice at line 2, column 2",
        ),
        ("1 2", "unexpected `2` after the value at line 1, column 3"),
        ("[-]", "expected a digit, found `]` at line 1, column 3"),
        (
            "[1.]",
            "expected a digit after the `.`, found `]` at line 1, column 4",
        ),
    ];
    for (json, expected) in cases {
        assert_eq!(parse_error(json), expected, "for {json:?}");
    }
    assert_eq!(
        parse_error("[1e]"),
        "expected a digit in the exponent, found `]` at line 1, column 4"
    );
    assert_eq!(
        parse_error("nul"),
        "expected a value, found `n` at line 1, column 1"
    );
}

#[test]
fn comments_single_quotes_and_nan_are_not_json() {
    assert!(parse_error("// c\\n1").starts_with("expected a value, found `/`"));
    assert!(parse_error("['a']").starts_with("expected a value, found `'`"));
    assert!(parse_error("NaN").starts_with("expected a value, found `N`"));
}

#[test]
fn strings_read_their_escapes_and_write_them_back() {
    let out = run(r#"
var doc = (try JsonNode.Parse("[\"a\\n\\t\\\"\\\\\\/\\u00e9\\ud83d\\ude00\\u0001\", \"é😀\"]")).OrThrow("bad")
Console.WriteLine(doc.Get(0).GetString().Length)
Console.WriteLine(doc)
"#);
    assert_eq!(out, "9\n[\"a\\n\\t\\\"\\\\/é😀\\u0001\",\"é😀\"]\n");
}

#[test]
fn the_nesting_limit_is_512_levels_and_the_reader_keeps_no_recursion() {
    let ok = run("var text = \"\"\nfor i in 0..512 { text += \"[\" }\nfor i in 0..512 { text += \"]\" }\nvar node, err = try JsonNode.Parse(text)\nConsole.WriteLine(err == null)\n");
    assert_eq!(ok, "true\n");
    let deep = run("var text = \"\"\nfor i in 0..513 { text += \"[\" }\nvar node, err = try JsonNode.Parse(text)\nif err != null { Console.WriteLine(err.Message) }\n");
    assert_eq!(
        deep,
        "the nesting is deeper than 512 levels at line 1, column 513\n"
    );
    // A tree that deep, built in code, is written with no recursion: the
    // limit is a rule about texts, not about the machine.
    let built = run("var inner = new JsonArray()\nvar root = inner\nfor i in 0..20000 {\n  var next = new JsonArray()\n  inner.Add(next)\n  inner = next\n}\nConsole.WriteLine(root.ToString().Length)\nConsole.WriteLine(inner.Path.Length > 0)\n");
    assert_eq!(built, "40002\ntrue\n");
}

#[test]
fn the_getters_name_the_place_and_the_kinds() {
    let setup = "var doc = (try JsonNode.Parse(\"\\{\\\"items\\\": [1, \\{\\\"na me\\\": 2}], \\\"n\\\": null}\")).OrThrow(\"bad\")\n";
    assert_eq!(
        thrown(
            "ConversionError",
            &format!(
                "{setup}Console.WriteLine(doc.Get(\"items\").Get(1).Get(\"na me\").GetString())"
            )
        ),
        "$.items[1][\"na me\"] is an Int, not a String"
    );
    assert_eq!(
        thrown(
            "ConversionError",
            &format!("{setup}doc.Get(\"n\").GetBool()")
        ),
        "$.n is null, not a Bool"
    );
    assert_eq!(
        thrown("ConversionError", &format!("{setup}doc.Get(0)")),
        "$ is an Object, not an Array"
    );
    assert_eq!(
        thrown(
            "ConversionError",
            &format!("{setup}doc.Get(\"items\").Get(\"x\")")
        ),
        "$.items is an Array, not an Object"
    );
    assert_eq!(
        thrown("ConversionError", &format!("{setup}doc.GetFloat()")),
        "$ is an Object, not a Float"
    );
    assert_eq!(
        thrown("ConversionError", &format!("{setup}doc.AsArray()")),
        "$ is an Object, not an Array"
    );
    let out = run(&format!(
        "{setup}Console.WriteLine(doc.Get(\"items\").Get(0).GetFloat())\nConsole.WriteLine(doc.Get(\"items\").Get(0).GetInt())\n"
    ));
    assert_eq!(out, "1.0\n1\n");
}

#[test]
fn a_missing_key_and_an_index_outside_say_where() {
    assert_eq!(
        thrown(
            "KeyNotFoundError",
            "var o = new JsonObject()\nvar p = new JsonObject()\np[\"in\"] = o\nConsole.WriteLine(o[\"x\"])"
        ),
        "the key \"x\" is not in the JsonObject at $.in"
    );
    assert_eq!(
        thrown(
            "IndexError",
            "var a = (try JsonNode.Parse(\"[1, 2]\")).OrThrow(\"bad\")\nConsole.WriteLine(a.Get(5))"
        ),
        "index 5 is outside the JsonArray at $, whose length is 2"
    );
    assert_eq!(
        thrown("IndexError", "var a = new JsonArray()\na.RemoveAt(0)"),
        "index 0 is outside the JsonArray at $, whose length is 0"
    );
    assert_eq!(
        thrown(
            "IndexError",
            "var a = new JsonArray()\na[-1] = JsonValue.Null"
        ),
        "index -1 is outside the JsonArray at $, whose length is 0"
    );
}

#[test]
fn building_a_tree_checks_keys_cycles_and_floats() {
    assert_eq!(
        thrown(
            "ArgumentError",
            "var o = new JsonObject()\no.Add(\"a\", JsonValue.Null)\no.Add(\"a\", JsonValue.Null)"
        ),
        "the key \"a\" is already in the JsonObject at $"
    );
    assert_eq!(
        thrown(
            "ArgumentError",
            "var a = new JsonArray()\nvar b = new JsonArray()\nb.Add(a)\na.Add(b)"
        ),
        "a JsonNode cannot hold itself"
    );
    assert_eq!(
        thrown("ArgumentError", "var a = new JsonArray()\na.Add(a)"),
        "a JsonNode cannot hold itself"
    );
    assert_eq!(
        thrown("ArgumentError", "JsonValue.FromFloat(0.0 / 0.0)"),
        "NaN and the infinities cannot be written in JSON"
    );
    assert_eq!(
        thrown("ArgumentError", "JsonValue.FromFloat(1.0 / 0.0)"),
        "NaN and the infinities cannot be written in JSON"
    );
}

#[test]
fn paths_follow_the_node_to_where_it_is_now() {
    let out = run(r#"
var doc = (try JsonNode.Parse("\{\"a\": [\{\"b\": 1}, 2]}")).OrThrow("bad")
var item = doc.Get("a").Get(0)
Console.WriteLine(item.Path)
doc.Get("a").AsArray().RemoveAt(0)
Console.WriteLine(item.Path)
Console.WriteLine(doc.Get("a").Get(0).Path)
var other = new JsonObject()
other.Add("moved", item)
Console.WriteLine(item.Path)
Console.WriteLine(new JsonArray().Path)
"#);
    assert_eq!(out, "$.a[0]\n$\n$.a[0]\n$.moved\n$\n");
}

#[test]
fn an_object_keeps_its_order_and_a_loop_sees_changes() {
    let out = run(r#"
var o = new JsonObject()
o["b"] = JsonValue.FromInt(1)
o["a"] = JsonValue.FromInt(2)
o["b"] = JsonValue.FromInt(3)
Console.WriteLine(o)
Console.WriteLine(o.Remove("b"))
Console.WriteLine(o.Remove("b"))
o["b"] = JsonValue.FromInt(4)
Console.WriteLine(o.Keys)
Console.WriteLine(o.ContainsKey("a"))
Console.WriteLine(o.GetOrNull("zz") == null)
var seen: List<String> = []
for key, node in o {
  seen.Add(key)
  if key == "a" { o["c"] = JsonValue.Null }
}
Console.WriteLine(seen)
"#);
    assert_eq!(
        out,
        "{\"b\":3,\"a\":2}\ntrue\nfalse\n[\"a\", \"b\"]\ntrue\ntrue\n[\"a\", \"b\", \"c\"]\n"
    );
}

#[test]
fn the_indented_form_has_two_spaces_and_no_final_line_break() {
    let out = run(r#"
var doc = (try JsonNode.Parse("\{\"a\": [1, \{\"b\": []}], \"c\": \{}}")).OrThrow("bad")
Console.WriteLine(doc.ToJson(true))
Console.WriteLine(doc.ToJson(false) == doc.ToString())
Console.WriteLine(JsonValue.FromString("x").ToJson(true))
"#);
    assert_eq!(
        out,
        "{\n  \"a\": [\n    1,\n    {\n      \"b\": []\n    }\n  ],\n  \"c\": {}\n}\ntrue\n\"x\"\n"
    );
}

#[test]
fn floats_are_written_so_they_read_back_the_same() {
    let out = run(r#"
var a = new JsonArray()
a.Add(JsonValue.FromFloat(7.0))
a.Add(JsonValue.FromFloat(0.1))
a.Add(JsonValue.FromFloat(-0.000001))
a.Add(JsonValue.FromInt(7))
Console.WriteLine(a)
var back = (try JsonNode.Parse(a.ToString())).OrThrow("bad")
Console.WriteLine(back.Get(0).IsInt)
Console.WriteLine(back.Get(3).IsInt)
Console.WriteLine(back.Get(1).GetFloat() == 0.1)
"#);
    assert_eq!(out, "[7.0,0.1,-0.000001,7]\nfalse\ntrue\ntrue\n");
}

#[test]
fn nodes_are_equal_only_when_they_are_the_same_object() {
    let out = run(r#"
var a = JsonValue.FromInt(1)
var b = JsonValue.FromInt(1)
Console.WriteLine(a == b)
Console.WriteLine(a == a)
"#);
    assert_eq!(out, "false\ntrue\n");
}
