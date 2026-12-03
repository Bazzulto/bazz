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
