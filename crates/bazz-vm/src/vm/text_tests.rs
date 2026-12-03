//! Programs that use `Bazzulto.Text`, run end to end: every normative
//! message of spec chapter 18 and the behavior of each member.

use bazz_check::{check, SourceFile, MAIN};

use super::{run_keeping_heap, Failure, Options};
use crate::heap::Heap;

fn run_text(source: &str) -> (String, Option<Failure>) {
    let files = [SourceFile {
        path: MAIN.to_string(),
        source: format!("import Bazzulto.Text\n{source}"),
    }];
    let mut result = check(&files);
    let errors: Vec<_> = result
        .diagnostics
        .iter()
        .map(|found| found.diagnostic.render(MAIN, &files[0].source))
        .collect();
    assert!(!result.has_errors(), "errors:\n{}", errors.join("\n"));
    let mut out = Vec::new();
    let (outcome, _) = run_keeping_heap(
        &mut result.program,
        &result.files,
        &mut out,
        Options::default(),
        Heap::new(),
        Vec::new(),
    );
    (String::from_utf8(out).expect("UTF-8"), outcome.err())
}

fn ok(source: &str) -> String {
    let (out, failure) = run_text(source);
    assert_eq!(failure, None, "failed after printing:\n{out}");
    out
}

#[test]
fn a_string_builder_builds_and_chains() {
    let out = ok(r#"
var b = new StringBuilder("año")
b.Append(1).AppendLine("x").Append(null).Append([1, 2])
Console.WriteLine(b.Length)
b.Clear().Append("abc").Insert(3, "!").Insert(0, 7)
Console.WriteLine(b)
b[1] = 'ñ'
Console.WriteLine(b[1])
Console.WriteLine(b.Remove(0, 1).ToString())
var text = b.ToString()
b.Append("more")
Console.WriteLine(text)
"#);
    assert_eq!(out, "16\n7abc!\nñ\nñbc!\nñbc!\n");
}

#[test]
fn string_builder_failures_have_the_spec_messages() {
    let out = ok(r#"
var b = new StringBuilder("abc")
try { b[3] } catch (e: IndexError) { Console.WriteLine(e.Message) }
try { b[-1] = 'x' } catch (e: IndexError) { Console.WriteLine(e.Message) }
try { b.Insert(4, "x") } catch (e: IndexError) { Console.WriteLine(e.Message) }
try { b.Remove(2, 5) } catch (e: IndexError) { Console.WriteLine(e.Message) }
try { b.Remove(-1, 1) } catch (e: IndexError) { Console.WriteLine(e.Message) }
try { b.Remove(0, -2) } catch (e: ArgumentError) { Console.WriteLine(e.Message) }
"#);
    assert_eq!(
        out,
        "index 3 is outside the StringBuilder, whose length is 3\n\
         index -1 is outside the StringBuilder, whose length is 3\n\
         index 4 is outside the StringBuilder, whose length is 3\n\
         the range 2 to 7 is outside the StringBuilder, whose length is 3\n\
         the range -1 to 0 is outside the StringBuilder, whose length is 3\n\
         the count -2 is negative\n"
    );
}

#[test]
fn a_regex_finds_captures_and_nulls() {
    let out = ok(r#"
var date = (try new Regex("^([0-9]\{4})-([0-9]\{2})-([0-9]\{2})$")).OrThrow("bad")
var found = date.Match("2026-12-03")
if found != null {
  Console.WriteLine("{found.Value} {found.Index} {found.Length} {found.Groups}")
}
Console.WriteLine(date.Match("2026-1-03") == null)
var either = (try new Regex("(a)|(b)")).OrThrow("bad")
var m = either.Match("xb")
if m != null { Console.WriteLine("{m.Groups} {m.Index} {m}") }
Console.WriteLine(date.Pattern)
"#);
    assert_eq!(
        out,
        "2026-12-03 0 10 [\"2026-12-03\", \"2026\", \"12\", \"03\"]\ntrue\n\
         [\"b\", null, \"b\"] 1 b\n^([0-9]{4})-([0-9]{2})-([0-9]{2})$\n"
    );
}

#[test]
fn matches_replace_and_split_follow_the_spec() {
    let out = ok(r#"
var a = (try new Regex("a*")).OrThrow("bad")
Console.WriteLine(a.Matches("baac").Map(m => "{m.Index}:{m.Value}"))
Console.WriteLine(a.Replace("baac", "-"))
Console.WriteLine(a.Split("baac"))
var pair = (try new Regex("([a-z]+)=([a-z]*)|(x)")).OrThrow("bad")
Console.WriteLine(pair.Replace("k=v k= x", "<$2|$1|$3|$$|$0|$z>"))
var comma = (try new Regex(",")).OrThrow("bad")
Console.WriteLine(comma.Split("nothing"))
Console.WriteLine(comma.Split("a,b,"))
Console.WriteLine(comma.Replace("a,b", m => m.Value + m.Value))
"#);
    assert_eq!(
        out,
        "[\"0:\", \"1:aa\", \"3:\", \"4:\"]\n-b--c-\n[\"\", \"b\", \"\", \"c\", \"\"]\n\
         <v|k||$|k=v|$z> <|k||$|k=|$z> <||x|$|x|$z>\n[\"nothing\"]\n[\"a\", \"b\", \"\"]\na,,b\n"
    );
}

#[test]
fn ignore_case_and_escape_work_through_the_class() {
    let out = ok(r#"
var r = (try new Regex("hello [a-c]+", true)).OrThrow("bad")
Console.WriteLine(r.IsMatch("say HELLO ABBA"))
Console.WriteLine((try new Regex("hello")).OrThrow("bad").IsMatch("HELLO"))
var literal = (try new Regex(Regex.Escape("a.b*"))).OrThrow("bad")
Console.WriteLine(literal.IsMatch("xa.b*"))
Console.WriteLine(literal.IsMatch("xaxb"))
"#);
    assert_eq!(out, "true\nfalse\ntrue\nfalse\n");
}

#[test]
fn a_pattern_with_a_mistake_throws_a_format_error() {
    let out = ok(r#"
for p in ["(a", "a)", "[a", "*a", "a\{x", "a\{5,2}", "a\{300}", "[z-a]", "[[:foo:]]", "\\q", "a\\"] {
  try {
    new Regex(p)
  } catch (e: FormatError) {
    Console.WriteLine(e.Message)
  }
}
"#);
    assert_eq!(
        out,
        "\"(a\" is not a Regex: a ( is not closed\n\
         \"a)\" is not a Regex: a ) closes no group\n\
         \"[a\" is not a Regex: a [ is not closed\n\
         \"*a\" is not a Regex: a `*` has nothing to repeat\n\
         \"a{x\" is not a Regex: a { is not a repetition\n\
         \"a{5,2}\" is not a Regex: {5,2} has its larger number first\n\
         \"a{300}\" is not a Regex: {300} repeats more than 255 times\n\
         \"[z-a]\" is not a Regex: the range z-a goes backwards\n\
         \"[[:foo:]]\" is not a Regex: [:foo:] is not a class\n\
         \"\\\\q\" is not a Regex: \\q is not an escape\n\
         \"a\\\\\" is not a Regex: a \\ ends the pattern\n"
    );
}

#[test]
fn a_replacement_function_that_throws_stops_the_replace() {
    let out = ok(r#"
function Refuse(m: Match) String throws {
  throw new Error("no {m.Value}")
}
var digit = (try new Regex("[0-9]")).OrThrow("bad")
try {
  Console.WriteLine(digit.Replace("a1", Refuse))
} catch (e: Error) {
  Console.WriteLine(e.Message)
}
"#);
    assert_eq!(out, "no 1\n");
}

#[test]
fn a_pathological_pattern_ends_at_once() {
    let out = ok(r#"
var regex = (try new Regex("(a*)*b")).OrThrow("bad")
var text = new StringBuilder()
for i in 0..20000 { text.Append("a") }
Console.WriteLine(regex.IsMatch(text.ToString()))
"#);
    assert_eq!(out, "false\n");
}
