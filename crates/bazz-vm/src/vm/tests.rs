//! Programs run end to end: checked by bazz-check, then run here, with
//! their output compared. The golden programs in tests/golden/ cover the
//! common paths; these cover the corners: exceptions and their traces,
//! fatal errors, release builds, closures, and the garbage collector under
//! load.

use bazz_check::{check, CheckResult, SourceFile, MAIN};

use super::{run_keeping_heap, Failure, Options};

mod commandline;
mod io;
use crate::heap::Heap;

/// Runs `source` as `main.bazz`: what it printed, how it failed, and the
/// heap.
fn run_with(source: &str, options: Options) -> (String, Option<Failure>, Heap) {
    run_files(&[(MAIN, source)], options, Heap::new())
}

fn checked(files: &[(&str, &str)]) -> CheckResult {
    let sources: Vec<SourceFile> = files
        .iter()
        .map(|(path, source)| SourceFile {
            path: path.to_string(),
            source: source.to_string(),
        })
        .collect();
    let source = files[0].1;
    let result = check(&sources);
    let errors: Vec<_> = result
        .diagnostics
        .iter()
        .map(|found| found.diagnostic.render(MAIN, source))
        .collect();
    assert!(
        !result.has_errors(),
        "the program has errors:\n{}",
        errors.join("\n")
    );
    result
}

fn run_files(
    files: &[(&str, &str)],
    options: Options,
    heap: Heap,
) -> (String, Option<Failure>, Heap) {
    let mut result = checked(files);
    let mut out = Vec::new();
    let (outcome, heap) = run_keeping_heap(
        &mut result.program,
        &result.files,
        &mut out,
        options,
        heap,
        Vec::new(),
    );
    (
        String::from_utf8(out).expect("UTF-8 output"),
        outcome.err(),
        heap,
    )
}

fn run(source: &str) -> String {
    let (out, failure, _) = run_with(source, Options::default());
    assert_eq!(failure, None, "the program failed; it printed:\n{out}");
    out
}

/// The class and message of the exception nobody caught, and the line and
/// column where it was thrown.
fn exception_of(source: &str) -> (String, String, usize, usize) {
    let (_, failure, _) = run_with(source, Options::default());
    let Some(Failure::Uncaught {
        class,
        message,
        trace,
    }) = failure
    else {
        panic!("no uncaught exception: {failure:?}");
    };
    let position = trace[0].site.1.start_position(source);
    (class, message, position.line, position.column)
}

/// What `bazz` prints on stderr when the program fails.
fn rendered_failure(source: &str, heap: Heap) -> (String, String) {
    let (out, failure, _) = run_files(&[(MAIN, source)], Options::default(), heap);
    let failure = failure.expect("the program fails");
    let names = vec![MAIN.to_string()];
    (out, failure.render(&[source], &names))
}

#[test]
fn arithmetic_throws_instead_of_wrapping() {
    let (class, message, line, column) =
        exception_of("var big = 9223372036854775807\nvar bigger = big + 1\n");
    assert_eq!(class, "OverflowError");
    assert_eq!(message, "the result does not fit in an Int");
    assert_eq!((line, column), (2, 14));
    let (class, message, ..) = exception_of("var zero = 0\nConsole.WriteLine(1 / zero)\n");
    assert_eq!(
        (class.as_str(), message.as_str()),
        ("DivideByZeroError", "division by zero")
    );
    let (_, message, ..) = exception_of("var b: Byte = 200\nvar c: Byte = 100\nvar d = b + c\n");
    assert_eq!(message, "the result does not fit in a Byte");
    assert_eq!(run("Console.WriteLine(1.0 / 0)\n"), "Infinity\n");
}

#[test]
fn lists_and_conversions_throw_out_of_range() {
    let (_, message, line, column) = exception_of("var xs = [1, 2]\nConsole.WriteLine(xs[2])\n");
    assert_eq!(message, "index 2 is outside the list, whose length is 2");
    assert_eq!((line, column), (2, 19));
    let (_, message, ..) = exception_of("var xs: List<Int> = []\nConsole.WriteLine(xs.First())\n");
    assert_eq!(message, "First() on an empty list");
    let (_, message, ..) = exception_of("var n = 300\nConsole.WriteLine(n.ToByte())\n");
    assert_eq!(message, "300 does not fit in a Byte");
}

#[test]
fn a_switch_that_matches_nothing_throws() {
    let (_, message, ..) =
        exception_of("var n = 5\nvar s = n switch { 0 => \"zero\", 1 => \"one\" }\n");
    assert_eq!(message, "no arm of the switch matches 5");
}

#[test]
fn a_template_read_while_running_is_checked_then() {
    // A variable is not a constant, so its template is checked only here.
    let source = "var t = \"\\{0} and \\{1}\"\nConsole.WriteLine(t.Format(1))\n";
    let (_, message, ..) = exception_of(source);
    assert_eq!(
        message,
        "the template has a placeholder {1}, but 1 argument is given"
    );
    assert_eq!(
        run("var t = \"\\{\\{\\{0}}}\"\nConsole.WriteLine(t.Format(7))\n"),
        "{7}\n"
    );
}

#[test]
fn debug_assert_runs_only_in_a_debug_build() {
    let source = "function Loud() Bool {\n  Console.WriteLine(\"evaluated\")\n  return false\n}\nDebug.Assert(Loud(), \"broken\")\n";
    let (out, failure, _) = run_with(source, Options::default());
    assert_eq!(out, "evaluated\n");
    assert_eq!(failure.expect("an exception").message(), "broken");
    let (out, failure, _) = run_with(source, Options { release: true });
    assert_eq!((out.as_str(), failure), ("", None));
}

#[test]
fn an_exception_runs_finally_then_the_deferred_calls_on_its_way_out() {
    let source = "function Work() throws {\n  defer Console.WriteLine(\"defer 1\")\n  defer Console.WriteLine(\"defer 2\")\n  try {\n    throw new Error(\"stop\")\n  } finally {\n    Console.WriteLine(\"finally\")\n  }\n}\ntry {\n  Work()\n} catch (e: Error) {\n  Console.WriteLine(\"caught {e}\")\n}\n";
    assert_eq!(run(source), "finally\ndefer 2\ndefer 1\ncaught stop\n");
    // Uncaught, they run too, before the trace is printed.
    let source = "function Work() throws {\n  defer Console.WriteLine(\"cleanup\")\n  throw new Error(\"stop\")\n}\nWork()\n";
    let (out, failure, _) = run_with(source, Options::default());
    assert_eq!(out, "cleanup\n");
    assert_eq!(failure.expect("an exception").message(), "stop");
}

#[test]
fn finally_runs_on_every_way_out() {
    let source = "function Early() Int {\n  try {\n    return 1\n  } finally {\n    Console.WriteLine(\"after return\")\n  }\n}\nfunction Parse(t: String) Int throws {\n  try {\n    return Int.Parse(t)\n  } finally {\n    Console.WriteLine(\"after throw\")\n  }\n}\nfor i in 0..3 {\n  try {\n    if i == 1 { continue }\n    if i == 2 { break }\n  } finally {\n    Console.WriteLine(\"round {i}\")\n  }\n}\nConsole.WriteLine(Early())\nConsole.WriteLine(try Parse(\"x\"))\n";
    assert_eq!(
        run(source),
        "round 0\nround 1\nround 2\nafter return\n1\nafter throw\n(null, \"x\" is not an Int)\n"
    );
}

#[test]
fn a_later_exception_replaces_the_one_going_on() {
    // One thrown in `finally`.
    let source = "try {\n  try {\n    throw new Error(\"first\")\n  } finally {\n    throw new Error(\"second\")\n  }\n} catch (e: Error) {\n  Console.WriteLine(e)\n}\n";
    assert_eq!(run(source), "second\n");
    // One thrown by a deferred call: the other deferred calls still run.
    let source = "function Fail() throws {\n  throw new Error(\"from defer\")\n}\nfunction Work() throws {\n  defer Console.WriteLine(\"still runs\")\n  defer Fail()\n  throw new Error(\"first\")\n}\nvar err = try Work()\nConsole.WriteLine(err)\n";
    assert_eq!(run(source), "still runs\nfrom defer\n");
    // A `catch` takes only what the block threw, not what it throws itself.
    let source = "try {\n  try {\n    throw new IndexError(\"a\")\n  } catch (e: IndexError) {\n    throw new FormatError(\"b\")\n  } catch (e: Error) {\n    Console.WriteLine(\"never\")\n  }\n} catch (e: FormatError) {\n  Console.WriteLine(\"outer {e}\")\n}\n";
    assert_eq!(run(source), "outer b\n");
}

#[test]
fn catch_matches_by_class_and_takes_the_first_that_fits() {
    let source = "function Probe(k: Int) String {\n  try {\n    var xs = [1]\n    if k == 0 { return \"{xs[5]}\" }\n    if k == 1 { return \"{1 / (k - 1)}\" }\n    throw new Error(\"plain\")\n  } catch (e: IndexError) {\n    return \"index\"\n  } catch (e: DivideByZeroError) {\n    return \"zero: {e.Message}\"\n  } catch (e: Error) {\n    return \"error: {typeof(e).Name} {typeof(e).Base}\"\n  }\n}\nConsole.WriteLine(\"{Probe(0)} | {Probe(1)} | {Probe(2)}\")\nvar b = new IndexError(\"made\")\nConsole.WriteLine(\"{typeof(b).Name} {typeof(b).Base} {b}\")\n";
    assert_eq!(
        run(source),
        "index | zero: division by zero | error: Error Object\nIndexError Error made\n"
    );
}

#[test]
fn throw_alone_keeps_the_trace_and_throw_e_starts_a_new_one() {
    let again = "function Inner() throws {\n  throw new Error(\"x\")\n}\nfunction Outer() throws {\n  try {\n    Inner()\n  } catch (e: Error) {\n    throw\n  }\n}\nOuter()\n";
    let (_, failure, _) = run_with(again, Options::default());
    let lines: Vec<String> = failure
        .expect("an exception")
        .trace()
        .iter()
        .map(|line| line.function.clone())
        .collect();
    assert_eq!(lines, ["Inner", "Outer", "the script"]);
    let new = again.replace("    throw\n", "    throw e\n");
    let (_, failure, _) = run_with(&new, Options::default());
    let trace = failure.expect("an exception").trace().to_vec();
    assert_eq!(trace[0].function, "Outer");
    assert_eq!(trace[0].site.1.start_position(&new).line, 8);
}

#[test]
fn the_try_expression_gives_a_result_of_every_shape() {
    let source = "function Pair(k: Int) (Int, String) throws {\n  if k == 0 { throw new Error(\"none\") }\n  return k, \"x\"\n}\nfunction Save(ok: Bool) throws {\n  if !ok { throw new Error(\"disk\") }\n}\nfunction Parse(t: String) Int throws {\n  if t == \"\" { throw new Error(\"empty\") }\n  return Int.Parse(t)\n}\nConsole.WriteLine(try Pair(1))\nConsole.WriteLine(try Pair(0))\nConsole.WriteLine(try Save(true))\nConsole.WriteLine(try Save(false))\nConsole.WriteLine(try Parse(\"7\"))\nConsole.WriteLine(try Parse(\"x\"))\nConsole.WriteLine(try Parse(\"\"))\nvar r = try Parse(\"8\")\nConsole.WriteLine(try r)\nvar f: Float = (try 3).OrElse(0)\nConsole.WriteLine(f)\n";
    assert_eq!(
        run(source),
        "(1, \"x\", null)\n(null, null, none)\nnull\ndisk\n(7, null)\n(null, \"x\" is not an Int)\n(null, empty)\n(8, null)\n3.0\n"
    );
}

#[test]
fn or_throw_wraps_the_error_of_the_result() {
    let source = "try {\n  (try Int.Parse(\"x\")).OrThrow(\"reading\")\n} catch (e: Error) {\n  Console.WriteLine(e)\n  Console.WriteLine(e.Inner)\n  Console.WriteLine(typeof(e.Inner).Name)\n}\nConsole.WriteLine((try Int.Parse(\"5\")).OrThrow(\"no\"))\n";
    assert_eq!(
        run(source),
        "reading: \"x\" is not an Int\n\"x\" is not an Int\nFormatError\n5\n"
    );
}

#[test]
fn an_uncaught_exception_prints_its_class_message_and_trace() {
    let source = "class Stack {\n  items: List<Int> = []\n  public function Pop() Int {\n    return items[items.Length - 1]\n  }\n}\nvar f = (s: Stack) => s.Pop()\nConsole.WriteLine([new Stack()].Map(f))\n";
    let (_, rendered) = rendered_failure(source, Heap::new());
    assert_eq!(
        rendered,
        "\
uncaught IndexError: index -1 is outside the list, whose length is 0
  at Stack.Pop (main.bazz:4:12)
  at a lambda (main.bazz:7:25)
  at the script (main.bazz:8:33)
"
    );
}

#[test]
fn a_long_trace_shows_its_two_ends() {
    let source = "function Down(n: Int) Int throws {\n  if n == 0 { throw new Error(\"bottom\") }\n  return Down(n - 1)\n}\nDown(30)\n";
    let (_, rendered) = rendered_failure(source, Heap::new());
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(lines.len(), 1 + 10 + 1 + 10);
    assert_eq!(lines[0], "uncaught Error: bottom");
    assert_eq!(lines[1], "  at Down (main.bazz:2:15)");
    assert_eq!(lines[11], "  ...");
    assert_eq!(lines[21], "  at the script (main.bazz:5:1)");
}

#[test]
fn deep_recursion_is_the_fatal_error_of_a_full_call_stack() {
    let source = "function Down(n: Int) Int {\n  return Down(n + 1) + 1\n}\ntry {\n  Down(0)\n} catch (e: Error) {\n  Console.WriteLine(\"never caught\")\n} finally {\n  Console.WriteLine(\"never run\")\n}\n";
    let (out, rendered) = rendered_failure(source, Heap::new());
    assert_eq!(out, "");
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(lines[0], "fatal error: the call stack is full");
    assert_eq!(lines[1], "  at Down (main.bazz:2:10)");
    assert_eq!(lines.last(), Some(&"  at the script (main.bazz:5:3)"));
    // A List that holds itself nests as deep when it is shown.
    let source = "var xs: List<Object> = []\nxs.Add(xs)\nConsole.WriteLine(xs)\n";
    let (_, rendered) = rendered_failure(source, Heap::new());
    assert!(
        rendered.starts_with("fatal error: the call stack is full\n"),
        "{rendered}"
    );
}

#[test]
fn a_full_heap_is_the_fatal_error_of_exhausted_memory() {
    let source = "var kept: List<String> = []\nfor i in 0..100000 {\n  kept.Add(\"{i}\")\n}\n";
    let (_, rendered) = rendered_failure(source, Heap::limited(2000));
    assert!(
        rendered.starts_with("fatal error: memory is exhausted\n  at the script (main.bazz:3:"),
        "{rendered}"
    );
}

#[test]
fn an_exception_survives_a_collection_while_it_unwinds() {
    // The finally and the deferred call allocate while the Error is only
    // in a Rust `Result`: a collection there must keep it.
    let source = "function Work() throws {\n  defer Console.WriteLine(\"{[1, 2]} deferred\")\n  try {\n    throw new Error(\"kept {3}\")\n  } finally {\n    var junk = [\"a\", \"b\"].Map(x => x + x)\n  }\n}\nvar e = try Work()\nConsole.WriteLine(e)\n";
    let (out, failure, heap) = run_files(&[(MAIN, source)], Options::default(), Heap::stressed());
    assert_eq!(failure, None);
    assert_eq!(out, "[1, 2] deferred\nkept 3\n");
    assert!(heap.collections() > 0);
}

#[test]
fn each_round_of_a_loop_has_its_own_variable() {
    let source = "var fs: List<() => Int> = []\nfor i in 0..3 {\n  fs.Add(() => i)\n}\nConsole.WriteLine(fs.Map(f => f()))\n";
    assert_eq!(run(source), "[0, 1, 2]\n");
}

#[test]
fn recursion_and_a_lambda_that_throws() {
    let source = "function Fact(n: Int) Int {\n  if n <= 1 { return 1 }\n  return n * Fact(n - 1)\n}\nvar half = (n: Int) Int throws => Int.Parse(\"{n}\") / 2\nConsole.WriteLine(\"{Fact(10)} {(try half(9)).OrElse(0)}\")\n";
    assert_eq!(run(source), "3628800 4\n");
}

#[test]
fn a_try_gives_null_in_every_value_position() {
    let source = "function Pair(t: String) (Int, Int) throws {\n  var n = Int.Parse(t)\n  return n, n\n}\nConsole.WriteLine(try Pair(\"x\"))\nConsole.WriteLine((try Pair(\"2\")).OrElse((0, 0)))\nvar a, b, err = try Pair(\"y\")\nif err != null { Console.WriteLine(err) }\n";
    assert_eq!(
        run(source),
        "(null, null, \"x\" is not an Int)\n(2, 2)\n\"y\" is not an Int\n"
    );
}

/// The `Parse` of `IParsable<T>` reached through a type parameter: a
/// class of the program, the library's numbers, `Bool` and `Char`, from a
/// generic function, a lambda and a generic class.
#[test]
fn a_static_interface_method_runs_on_the_type_argument() {
    let source = "class Version : IParsable<Version> {\n  public major: Int\n  public new(major: Int) { this.major = major }\n  public static function Parse(text: String) Version throws {\n    return new Version(Int.Parse(text))\n  }\n  public override function ToString() String { return \"v{major}\" }\n}\nfunction Read<T>(text: String) T throws where T : IParsable<T> {\n  return T.Parse(text)\n}\nfunction ReadAll<T>(lines: List<String>) List<T> throws where T : IParsable<T> {\n  return lines.Map(line => T.Parse(line))\n}\nclass Reader<T> where T : IParsable<T> {\n  public function Read(text: String) T throws { return T.Parse(text) }\n}\nfunction Twice<T>(text: String) T throws where T : IParsable<T> {\n  var parse = T.Parse\n  return Read<T>(text)\n}\nConsole.WriteLine(Read<Version>(\"3\"))\nConsole.WriteLine(Read<Int>(\"-42\") + 1)\nConsole.WriteLine(ReadAll<Byte>([\"1\", \"255\"]))\nConsole.WriteLine(new Reader<Bool>().Read(\"false\"))\nConsole.WriteLine(Twice<Char>(\"x\"))\nConsole.WriteLine(Twice<Float32>(\"1.5\"))\nConsole.WriteLine(try Read<Version>(\"v4\"))\n";
    assert_eq!(
        run(source),
        "v3\n-41\n[1, 255]\nfalse\nx\n1.5\n(null, \"v4\" is not an Int)\n"
    );
}

/// What each `Parse` reads (spec chapter 13), and nothing more.
#[test]
fn parse_reads_exactly_its_text() {
    let source = "Console.WriteLine(Int.Parse(\"+7\"))\nConsole.WriteLine(Int.Parse(\"-9223372036854775808\"))\nConsole.WriteLine(UInt64.Parse(\"18446744073709551615\"))\nConsole.WriteLine(Float.Parse(\"-2.5E-1\"))\nConsole.WriteLine(Float.Parse(\"7\"))\nConsole.WriteLine(Float.Parse(\"-Infinity\"))\nConsole.WriteLine(Float.Parse(\"NaN\"))\nConsole.WriteLine(Float.Parse(\"1e-400\"))\nConsole.WriteLine(Bool.Parse(\"true\"))\nConsole.WriteLine(Char.Parse(\"ñ\"))\nfor text in [\" 1\", \"1_000\", \"0x10\", \"\", \"-\", \"1.5\", \"+-1\"] {\n  var n, err = try Int.Parse(text)\n  Console.WriteLine(err)\n}\nfor text in [\".5\", \"5.\", \"1e\", \"inf\", \"nan\", \"+Infinity\"] {\n  var n, err = try Float.Parse(text)\n  Console.WriteLine(err)\n}\n";
    assert_eq!(
        run(source),
        "7\n-9223372036854775808\n18446744073709551615\n-0.25\n7.0\n-Infinity\nNaN\n0.0\ntrue\nñ\n\" 1\" is not an Int\n\"1_000\" is not an Int\n\"0x10\" is not an Int\n\"\" is not an Int\n\"-\" is not an Int\n\"1.5\" is not an Int\n\"+-1\" is not an Int\n\".5\" is not a Float\n\"5.\" is not a Float\n\"1e\" is not a Float\n\"inf\" is not a Float\n\"nan\" is not a Float\n\"+Infinity\" is not a Float\n"
    );
}

#[test]
fn the_collector_runs_and_keeps_what_is_reachable() {
    // Every round makes garbage (Strings, Lists, closures and their
    // environments, a cycle through a closure), and keeps one value.
    let source = "class Node {\n  public next: Node?\n  public action: (() => Int)?\n  public new() {\n    this.next = null\n    this.action = null\n  }\n}\nvar kept: List<String> = []\nfor i in 0..3000 {\n  var node = new Node()\n  node.next = node\n  node.action = () => i\n  var words = \"a b c {i}\".Split(\" \")\n  kept.Add(words[3])\n}\nConsole.WriteLine(\"{kept.Length} {kept[0]} {kept[2999]}\")\n";
    let (out, failure, heap) = run_with(source, Options::default());
    assert_eq!(failure, None);
    assert_eq!(out, "3000 0 2999\n");
    assert!(heap.collections() > 0, "no collection ran");
    // What survives is the kept Strings and a little more, not every
    // object the loop made (about 30000). Between two collections the heap
    // grows to its threshold, `GROWTH_FACTOR` times what survived the last
    // one, so that is how much more may still be there.
    let survivors = 3000 + crate::heap::INITIAL_THRESHOLD;
    assert!(
        heap.live() < survivors * (1 + crate::heap::GROWTH_FACTOR),
        "{} live",
        heap.live()
    );
}

/// Every golden program, with a collection before every allocation: a
/// value the machine forgot to root would be freed under it, and the
/// run would stop with a Rust panic or print something else.
#[test]
fn the_golden_programs_survive_a_collection_at_every_allocation() {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut programs: Vec<_> = std::fs::read_dir(&golden)
        .expect("tests/golden/ exists")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "bazz")
        })
        // A program with an `.in` reads the standard input of the process,
        // which this test does not feed: the golden harness runs it.
        .filter(|path| !path.with_extension("in").exists())
        // The programs that compile: no `.err`, or one that holds an
        // exception nobody caught or a fatal error.
        .filter(|path| {
            std::fs::read_to_string(path.with_extension("err")).map_or(true, |err| {
                err.starts_with("uncaught ") || err.starts_with("fatal error: ")
            })
        })
        .collect();
    programs.sort();
    assert!(programs.len() >= 7);
    for program in programs {
        let source = std::fs::read_to_string(&program).expect("readable");
        let expected = std::fs::read_to_string(program.with_extension("out")).expect("an .out");
        let (out, _, heap) = run_files(&[(MAIN, &source)], Options::default(), Heap::stressed());
        assert_eq!(out, expected, "{}", program.display());
        // Collecting before every allocation means collecting at all,
        // unless the program made one object at most: a recursion that
        // fills the call stack allocates nothing.
        assert!(
            heap.collections() > 0 || heap.live() <= 1,
            "{}",
            program.display()
        );
    }
}

/// The constructor `new` and `base(...)` run is the overload the checker
/// chose (`Program::constructor_calls`), and field initial values are set
/// before any constructor runs.
#[test]
fn overloaded_constructors_run_the_one_chosen() {
    let source = "class Shape {\n  public label: String = \"?\"\n  public new() { }\n  public new(label: String) { this.label = label }\n  public new(sides: Int) { this.label = \"{sides} sides\" }\n}\nclass Square : Shape {\n  public new() { base(4) }\n}\nvar dot = new Shape(\"dot\")\nConsole.WriteLine(\"{new Shape().label} {dot.label} {new Square().label}\")\n";
    assert_eq!(run(source), "? dot 4 sides\n");
}

/// Every exception of the table in spec chapter 10, with its class and
/// message word for word, and the place it points at.
#[test]
fn every_built_in_exception_is_the_one_the_spec_lists() {
    let cases: &[(&str, &str, &str, (usize, usize))] = &[
        (
            "var n, e = try Int.Parse(\"x\")\n(try Int.Parse(\"x\")).OrThrow(\"bad\")\n",
            "Error",
            "bad: \"x\" is not an Int",
            (2, 22),
        ),
        (
            "var n = Int.Parse(\"x1\")\n",
            "FormatError",
            "\"x1\" is not an Int",
            (1, 13),
        ),
        (
            "var n = Int.Parse(\"9223372036854775808\")\n",
            "ConversionError",
            "\"9223372036854775808\" does not fit in an Int",
            (1, 13),
        ),
        (
            "var n = Int64.Parse(\"99999999999999999999999999999999999999999\")\n",
            "ConversionError",
            "\"99999999999999999999999999999999999999999\" does not fit in an Int",
            (1, 15),
        ),
        (
            "var n = UInt8.Parse(\"-1\")\n",
            "ConversionError",
            "\"-1\" does not fit in a Byte",
            (1, 15),
        ),
        (
            "var n = Int32.Parse(\"2.0\")\n",
            "FormatError",
            "\"2.0\" is not an Int32",
            (1, 15),
        ),
        (
            "var x = Float.Parse(\"1e400\")\n",
            "ConversionError",
            "\"1e400\" does not fit in a Float",
            (1, 15),
        ),
        (
            "var x = Float32.Parse(\"1e39\")\n",
            "ConversionError",
            "\"1e39\" does not fit in a Float32",
            (1, 17),
        ),
        (
            "var x = Float64.Parse(\"one\")\n",
            "FormatError",
            "\"one\" is not a Float",
            (1, 17),
        ),
        (
            "var b = Bool.Parse(\"True\")\n",
            "FormatError",
            "\"True\" is not a Bool",
            (1, 14),
        ),
        (
            "var c = Char.Parse(\"ab\")\n",
            "FormatError",
            "\"ab\" is not a Char",
            (1, 14),
        ),
        (
            "var c = Char.FromCode(55296)\n",
            "ConversionError",
            "55296 is not the code of a character",
            (1, 14),
        ),
        (
            "enum Color { Red, Green }\nvar c = Color.FromInt(7)\n",
            "ConversionError",
            "no value of Color has the number 7",
            (2, 15),
        ),
        ("throw new Error(\"stop\")\n", "Error", "stop", (1, 1)),
        (
            "Debug.Assert(1 > 2, \"math\")\n",
            "AssertionError",
            "math",
            (1, 7),
        ),
        (
            "var big = 9223372036854775807\nvar more = 1\nmore += big\n",
            "OverflowError",
            "the result does not fit in an Int",
            (3, 1),
        ),
        (
            "var small = -9223372036854775807 - 1\nvar n = -small\n",
            "OverflowError",
            "the result does not fit in an Int",
            (2, 9),
        ),
        (
            "var b: Int32 = 2147483647\nvar one: Int32 = 1\nvar c = b + one\n",
            "OverflowError",
            "the result does not fit in an Int32",
            (3, 9),
        ),
        (
            "var xs = [9223372036854775807, 1]\nConsole.WriteLine(xs.Sum())\n",
            "OverflowError",
            "the result does not fit in an Int",
            (2, 22),
        ),
        (
            "var z = 0\nvar r = 5 % z\n",
            "DivideByZeroError",
            "division by zero",
            (2, 9),
        ),
        (
            "var f = 0.0 / 0\nConsole.WriteLine(f.ToInt())\n",
            "ConversionError",
            "NaN does not fit in an Int",
            (2, 21),
        ),
        (
            "var f = 2.5\nConsole.WriteLine((f * 200).ToByte())\n",
            "ConversionError",
            "500.0 does not fit in a Byte",
            (2, 29),
        ),
        (
            "var s = \"b\"\nvar n = s switch { \"a\" => 1 }\n",
            "SwitchError",
            "no arm of the switch matches \"b\"",
            (2, 9),
        ),
        (
            "var xs = [1]\nxs[3] = 2\n",
            "IndexError",
            "index 3 is outside the list, whose length is 1",
            (2, 1),
        ),
        (
            "var s = \"año\"\nConsole.WriteLine(s[3])\n",
            "IndexError",
            "index 3 is outside the String, whose length is 3",
            (2, 19),
        ),
        (
            "var xs = [1, 2]\nConsole.WriteLine(xs.First(x => x > 5))\n",
            "NotFoundError",
            "First(...) found no element that matches",
            (2, 22),
        ),
        (
            "var t = \"\\{0} \\{1} \\{2}\"\nConsole.WriteLine(t.Format(1, 2))\n",
            "FormatError",
            "the template has a placeholder {2}, but 2 arguments are given",
            (2, 21),
        ),
        (
            "var t = \"\\{name}\"\nConsole.WriteLine(t.Format(1))\n",
            "FormatError",
            "the template has `{name}`, which is not a placeholder",
            (2, 21),
        ),
        (
            "var t = \"\\{0\"\nConsole.WriteLine(t.Format(1))\n",
            "FormatError",
            "the template has a `{` that opens no placeholder",
            (2, 21),
        ),
        (
            "var t = \"x}\"\nConsole.WriteLine(t.Format(1))\n",
            "FormatError",
            "the template has a `}` that closes no placeholder",
            (2, 21),
        ),
        (
            "class Base {\n  public new() { Console.WriteLine(Show()) }\n  public function Show() String { return \"base\" }\n}\nclass Derived : Base {\n  label: String = \"derived\"\n  public new() { }\n  public override function Show() String { return this.label }\n}\nvar d = new Derived()\n",
            "UnsetFieldError",
            "`label` is read before it is set",
            (8, 56),
        ),
    ];
    for &(source, class, message, place) in cases {
        let (found_class, found, line, column) = exception_of(source);
        assert_eq!(found_class, class, "{source}");
        assert_eq!(found, message, "{source}");
        assert_eq!((line, column), place, "{source}");
    }
}

/// `typeof(T)` and the types objects record follow the type arguments of
/// the running call: a generic class, a generic base seen from a derived
/// class, and a generic function, inside a lambda too.
#[test]
fn type_arguments_are_known_while_generic_code_runs() {
    let source = "class Box<T> {\n  public value: T\n  public new(value: T) { this.value = value }\n  public function Kind() String { return typeof(T).Name }\n  public function Wrap() List<T> { return [value] }\n}\nclass IntBox : Box<Int> {\n  public new(n: Int) { base(n) }\n}\nclass Pair<U> : Box<U> {\n  public new(u: U) { base(u) }\n}\nfunction Describe<T>(value: T) String {\n  var f = () => typeof(T).Name\n  return \"{f()} in {typeof([value])}\"\n}\nfunction Twice<T>(value: T) String {\n  return Describe([value])\n}\nvar fb = new Box<Float>(1)\nvar ps = new Pair<String>(\"x\")\nConsole.WriteLine(\"{fb.value} {new IntBox(3).Kind()} {ps.Kind()} {typeof new Pair<Bool>(true).Wrap()}\")\nConsole.WriteLine(Describe(42))\nConsole.WriteLine(Twice(\"s\"))\n";
    assert_eq!(
        run(source),
        "1.0 Int String List<Bool>\nInt in List<Int>\nList<String> in List<List<String>>\n"
    );
}

/// A constructor's `params` collects its arguments as a function's does,
/// and library functions can be taken as values.
#[test]
fn constructor_params_and_library_functions_as_values() {
    let source = "class Bag {\n  public items: List<Int>\n  public new(params items: List<Int>) { this.items = items }\n}\nclass Pocket : Bag {\n  public new() { base(7, 8) }\n}\nConsole.WriteLine(\"{new Bag(1, 2).items} {new Bag().items} {new Bag([3]).items} {new Pocket().items}\")\nvar xs = [1]\nvar add = xs.Add\nadd(2)\nvar say = Console.WriteLine\nsay(xs)\nvar up = \"ab\".Upper\nsay(up())\n";
    assert_eq!(run(source), "[1, 2] [] [3] [7, 8]\n[1, 2]\nAB\n");
}

/// The order of construction (spec chapter 6): the base completely, then
/// the derived class's initial values, then the rest of its constructor.
#[test]
fn the_base_is_built_before_the_derived_initial_values() {
    let source = "function Note(text: String) Int {\n  Console.WriteLine(text)\n  return 0\n}\nclass Base {\n  a: Int = Note(\"base field\")\n  public new() { Note(\"base body\") }\n}\nclass Derived : Base {\n  b: Int = Note(\"derived field\")\n  public new() {\n    base()\n    Note(\"derived body\")\n  }\n}\nclass Quiet : Base {\n  c: Int = Note(\"quiet field\")\n}\nvar d = new Derived()\nvar q = new Quiet()\n";
    assert_eq!(
        run(source),
        "base field\nbase body\nderived field\nderived body\nbase field\nbase body\nquiet field\n"
    );
}

/// Floats show with a decimal point and the IEEE names; `Round` takes a
/// midpoint away from zero; Strings and Chars keep their quotes inside
/// other values; a class with no fields shows `{}`.
#[test]
fn values_show_as_the_spec_says() {
    let source = "class Empty {\n  public new() { }\n}\nvar zero = 0.0\nConsole.WriteLine(\"{7.0} {1.0 / zero} {-1.0 / zero} {zero / zero} {2.5.Round(0)} {(-2.5).Round(0)} {0.125.Round(2)}\")\nConsole.WriteLine([\"a\", \"b\\nc\\t\\\"d\\\"\\\\\"])\nConsole.WriteLine((1, 'x'))\nConsole.WriteLine(new Empty())\n";
    assert_eq!(
        run(source),
        "7.0 Infinity -Infinity NaN 3.0 -3.0 0.13\n[\"a\", \"b\\nc\\t\\\"d\\\"\\\\\"]\n(1, 'x')\nEmpty {}\n"
    );
}

const CONFIG: &str = "class ConfigError : Error {\n  public readonly path: String\n  public new(path: String, reason: String) {\n    base(\"{path}: {reason}\")\n    this.path = path\n  }\n  public function Hint() String { return \"check {path}: {base.Message}\" }\n}\nclass MissingKeyError : ConfigError {\n  public readonly key: String\n  public new(path: String, key: String) {\n    base(path, \"no key {key}\")\n    this.key = key\n  }\n}\nclass SlotError : IndexError {\n  public new(slot: Int) { base(\"slot {slot} is empty\") }\n  public override function ToString() String { return \"SlotError({this.Message})\" }\n}\n";

#[test]
fn a_class_derived_from_error_is_thrown_and_caught_by_its_bases() {
    let source = format!("{CONFIG}function Load(k: Int) throws {{\n  if k == 0 {{ throw new MissingKeyError(\"app.conf\", \"port\") }}\n  if k == 1 {{ throw new SlotError(7) }}\n  throw new ConfigError(\"x.conf\", \"broken\")\n}}\nfor k in 0..3 {{\n  try {{\n    Load(k)\n  }} catch (e: MissingKeyError) {{\n    Console.WriteLine(\"key {{e.key}} of {{e.path}}: {{e}}\")\n  }} catch (e: IndexError) {{\n    Console.WriteLine(\"index: {{e}} / {{e.Message}} / {{typeof(e).Base}}\")\n  }} catch (e: ConfigError) {{\n    Console.WriteLine(\"{{typeof(e).Name}} {{typeof(e).Base}}: {{e.Hint()}} inner={{e.Inner}}\")\n  }}\n}}\n");
    assert_eq!(
        run(&source),
        "key port of app.conf: app.conf: no key port\nindex: SlotError(slot 7 is empty) / slot 7 is empty / IndexError\nConfigError Error: check x.conf: x.conf: broken inner=null\n"
    );
}

#[test]
fn a_class_derived_from_error_is_an_error_everywhere() {
    // Thrown and taken by a `try` expression, wrapped by `.OrThrow`,
    // thrown again with `throw err`, and as an uncaught exception named by
    // its class.
    let source = format!("{CONFIG}function Save() throws {{\n  throw new ConfigError(\"s\", \"read-only\")\n}}\nvar wrapped = try (try Save()).OrThrow(\"saving\")\nConsole.WriteLine(\"{{wrapped}} | {{try Save()}}\")\nfunction Again() throws {{\n  var err = try Save()\n  if err != null {{ throw err }}\n}}\nConsole.WriteLine(try Again())\nthrow new MissingKeyError(\"a\", \"b\")\n");
    let (out, failure, _) = run_with(&source, Options::default());
    assert_eq!(out, "saving: s: read-only | s: read-only\ns: read-only\n");
    let Some(Failure::Uncaught { class, message, .. }) = failure else {
        panic!("an uncaught exception: {failure:?}");
    };
    assert_eq!(
        (class.as_str(), message.as_str()),
        ("MissingKeyError", "a: no key b")
    );
}

#[test]
fn a_string_that_cannot_grow_is_exhausted_memory() {
    // The heap lets no String or List grow past 4096 here: each way a
    // buffer grows stops with the fatal error, not with Rust's abort.
    let cases = [
        "var s = \"ab\"\nwhile true {\n  s = s + s\n}\n",
        "var s = \"ab\"\nwhile true {\n  s = \"{s}{s}\"\n}\n",
        "var xs = [\"abcdefgh\"]\nwhile true {\n  xs.Add(xs.Join(\"\"))\n}\n",
        "var s = \"ab\"\nwhile true {\n  s = (s + s).Upper()\n}\n",
        "var xs = [1]\nwhile true {\n  xs.Add(1)\n}\n",
    ];
    for source in cases {
        let (_, rendered) = rendered_failure(source, Heap::limited(4096));
        assert!(
            rendered.starts_with("fatal error: memory is exhausted\n"),
            "{source}\n{rendered}"
        );
    }
}

// ----- The virtual machine -----

/// A call of Bazz code is a frame in a `Vec`, not a Rust call, so a deep
/// recursion is only as deep as the budget of the call stack allows,
/// which is far more than the tree-walking interpreter of step 1 managed
/// (about 250 calls in a debug build). Every level keeps a String alive
/// while the levels below it make garbage, so the collector runs with
/// thousands of frames to walk.
#[test]
fn a_deep_recursion_runs_in_frames_and_its_values_survive_collections() {
    let source = r#"
function Down(n: Int) Int {
  var mine = "level {n}"
  if n == 0 { return 0 }
  var below = Down(n - 1)
  if mine != "level {n}" { return -1000000 }
  return below + mine.Length
}
Console.WriteLine(Down(10000))
"#;
    let (out, failure, heap) = run_with(source, Options::default());
    assert_eq!(failure, None);
    // "level n" has 6 characters plus the digits of n.
    let expected: usize = (1..=10000).map(|n: usize| 6 + n.to_string().len()).sum();
    assert_eq!(out, format!("{expected}\n"));
    assert!(heap.collections() > 0);
    // The same with a collection before every allocation, a little less
    // deep: every frame's slots must be roots.
    let shallow = source.replace("Down(10000)", "Down(1500)");
    let (out, failure, _) = run_files(&[(MAIN, &shallow)], Options::default(), Heap::stressed());
    assert_eq!(failure, None);
    let expected: usize = (1..=1500).map(|n: usize| 6 + n.to_string().len()).sum();
    assert_eq!(out, format!("{expected}\n"));
}

/// Code that runs without a `Call` instruction runs in the loop too: a
/// constructor, an initial value, a `get`, a `set`, an indexer, a function
/// a List method calls back, and an override of `ToString` or `Equals`
/// that `"{x}"` or `==` runs. So a recursion through any of them is as
/// deep as plain recursion: thousands of levels, with no Rust stack under
/// them (docs/06-vm.md, "Calls that run in the loop").
const RECURSION_THROUGH_THE_LOOP: &str = r#"
var deepest = -1
var remaining = 0
class Chain {
  public depth: Int
  public new(n: Int) {
    if n == 0 {
      depth = 0
    } else {
      depth = new Chain(n - 1).depth + 1
    }
  }
}
class Counter {
  n: Int
  public new(n: Int) { this.n = n }
  public Depth: Int {
    get {
      if n == 0 { return 0 }
      return new Counter(n - 1).Depth + 1
    }
  }
}
class Pusher {
  public Level: Int {
    set {
      if value == 0 {
        deepest = 0
      } else {
        new Pusher().Level = value - 1
      }
    }
  }
}
class Grid {
  public this[i: Int]: Int {
    get {
      if i == 0 { return 0 }
      return new Grid()[i - 1] + 1
    }
  }
}
class Link {
  public below: Link? = Next()
}
function Next() Link? {
  if remaining == 0 { return null }
  remaining -= 1
  return new Link()
}
function Nest(n: Int) Int {
  if n == 0 { return 0 }
  return [n].Map(x => Nest(x - 1))[0] + 1
}
class Node {
  public value: Int
  public next: Node?
  public new(value: Int, next: Node?) {
    this.value = value
    this.next = next
  }
  public override function ToString() String {
    var rest = next
    if rest == null { return "{value}" }
    return "{value} {rest}"
  }
  public override function Equals(other: Object?) Bool {
    var rest = next
    if rest == null { return true }
    return rest == rest
  }
}
function Run(levels: Int) {
  Console.WriteLine(new Chain(levels).depth)
  Console.WriteLine(new Counter(levels).Depth)
  new Pusher().Level = levels
  Console.WriteLine(deepest)
  Console.WriteLine(new Grid()[levels])
  remaining = levels / 2
  var top = new Link()
  Console.WriteLine(remaining)
  Console.WriteLine(Nest(levels / 2))
  var list = new Node(0, null)
  for i in 1..levels {
    list = new Node(i, list)
  }
  Console.WriteLine("{list}".Split(" ").Length)
  Console.WriteLine(list == list)
}
Run(LEVELS)
"#;

#[test]
fn recursion_through_constructors_accessors_and_callbacks_runs_in_the_loop() {
    // Every level is one frame (two for `Link` and `Nest`), far deeper
    // than the Rust stack allows nested loops.
    let source = RECURSION_THROUGH_THE_LOOP.replace("LEVELS", "10000");
    assert_eq!(
        run(&source),
        "10000\n10000\n0\n10000\n0\n5000\n10000\ntrue\n"
    );
    // A collection before every allocation, a little less deep: an object
    // half built and a `Map` half done are roots while their frames run.
    let shallow = RECURSION_THROUGH_THE_LOOP.replace("LEVELS", "300");
    let (out, failure, _) = run_files(&[(MAIN, &shallow)], Options::default(), Heap::stressed());
    assert_eq!(failure, None);
    assert_eq!(out, "300\n300\n0\n300\n0\n150\n300\ntrue\n");
}

#[test]
fn recursion_without_end_through_the_loop_fills_the_call_stack() {
    let cases = [
        (
            "class Loop {\n  public new() {\n    var again = new Loop()\n  }\n}\nvar first = new Loop()\n",
            "  at Loop.new (main.bazz:3:17)",
        ),
        (
            "class Loop {\n  public Forever: Int {\n    get { return Forever + 1 }\n  }\n}\nConsole.WriteLine(new Loop().Forever)\n",
            "  at Loop.Forever.get (main.bazz:3:18)",
        ),
        (
            "function Spin(n: Int) Int {\n  return [n].Map(x => Spin(x))[0]\n}\nSpin(0)\n",
            "  at Spin (main.bazz:2:14)",
        ),
    ];
    for (source, innermost) in cases {
        let (_, rendered) = rendered_failure(source, Heap::new());
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines[0], "fatal error: the call stack is full", "{source}");
        assert_eq!(lines[1], innermost, "{source}");
        assert!(lines.len() > 20, "{rendered}");
    }
}

/// The few calls that still nest the Rust stack (an override run while a
/// List is shown, here) stop sooner, but with the same fatal error, never
/// a crash of the Rust stack.
#[test]
fn recursion_through_a_nested_call_fills_the_call_stack_cleanly() {
    let source = "class Node {\n  public next: Node?\n  public new(next: Node?) { this.next = next }\n  public override function ToString() String {\n    var rest = next\n    if rest == null { return \"end\" }\n    return \"{[rest]}\"\n  }\n}\nvar list: Node? = null\nfor i in 0..200000 {\n  list = new Node(list)\n}\nConsole.WriteLine(\"{list}\".Length)\n";
    let (_, rendered) = rendered_failure(source, Heap::new());
    assert!(
        rendered.starts_with("fatal error: the call stack is full\n  at Node.ToString"),
        "{rendered}"
    );
}

/// A lambda written in generic code takes the type arguments of the call
/// that made it, every time: `Make<Float>` gives a lambda that converts
/// its Int to a Float, and the same lambda made by `Make<Int>` afterwards
/// does not, even though the Float one ran first (spec chapter 7,
/// "Lambdas in generic code").
#[test]
fn a_lambda_in_generic_code_converts_by_the_type_arguments_of_each_call() {
    let source = "function Make<T>() (T) => T {\n  return x => x\n}\nvar toFloat = Make<Float>()\nvar toInt = Make<Int>()\nConsole.WriteLine(\"{toFloat(2)} {toInt(2)} {toFloat(3)} {toInt(3)}\")\n";
    assert_eq!(run(source), "2.0 2 3.0 3\n");
}

/// After `&&`, `||`, a `try` expression or a `switch`, the next
/// instruction points at the whole expression, whichever branch ran: here
/// the List made after `||` is where memory runs out, in both orders.
#[test]
fn exhausted_memory_after_a_branch_points_at_the_whole_expression() {
    for condition in ["i >= 0 || i < 0", "i < 0 || i >= 0"] {
        let source = format!(
            "var kept: List<List<Bool>> = []\nfor i in 0..100000 {{\n  kept.Add([{condition}])\n}}\n"
        );
        let (_, rendered) = rendered_failure(&source, Heap::limited(2000));
        assert!(
            rendered.starts_with(
                "fatal error: memory is exhausted\n  at the script (main.bazz:3:13)\n"
            ),
            "{condition}\n{rendered}"
        );
    }
}

/// A long loop makes garbage at every round; the collector keeps the heap
/// near the size of what is still reachable.
#[test]
fn a_long_loop_collects_as_it_goes() {
    let source = r#"
var last = ""
var count = 0
for i in 0..200000 {
  var pair = ("round", i)
  var text = "{pair}"
  if i % 50000 == 0 { last = text }
  count += [i].Length
}
Console.WriteLine("{count} {last}")
"#;
    let (out, failure, heap) = run_with(source, Options::default());
    assert_eq!(failure, None);
    assert_eq!(out, "200000 (\"round\", 150000)\n");
    assert!(
        heap.collections() > 100,
        "{} collections",
        heap.collections()
    );
    assert!(
        heap.live() < crate::heap::INITIAL_THRESHOLD * 3,
        "{} live",
        heap.live()
    );
}

/// An exception thrown three calls down runs, on its way out, each
/// `finally` and each deferred call of every frame it leaves, innermost
/// first, while a collection runs at every allocation.
#[test]
fn an_exception_unwinds_several_frames_running_finally_and_defer() {
    let source = r#"
function Third() throws {
  defer Console.WriteLine("defer of Third {[3]}")
  try {
    throw new FormatError("deep")
  } finally {
    Console.WriteLine("finally of Third")
  }
}
function Second() throws {
  defer Console.WriteLine("defer of Second")
  try {
    Third()
  } catch (e: IndexError) {
    Console.WriteLine("never: wrong class")
  } finally {
    Console.WriteLine("finally of Second {[2].Map(x => x)}")
  }
}
function First() Int {
  for round in 0..2 {
    try {
      Second()
    } catch (e: Error) {
      Console.WriteLine("First caught {typeof(e).Name} {e} in round {round}")
      if round == 1 { return round }
    } finally {
      Console.WriteLine("finally of First")
    }
  }
  return -1
}
Console.WriteLine(First())
"#;
    let round = "finally of Third\ndefer of Third [3]\nfinally of Second [2]\ndefer of Second\n";
    let expected = format!(
        "{round}First caught FormatError deep in round 0\nfinally of First\n\
         {round}First caught FormatError deep in round 1\nfinally of First\n1\n"
    );
    let (out, failure, heap) = run_files(&[(MAIN, source)], Options::default(), Heap::stressed());
    assert_eq!(failure, None);
    assert_eq!(out, expected);
    assert!(heap.collections() > 0);
}

/// Each round of a loop, `for` or `while`, has its own variables: a
/// closure keeps the one of the round that made it. A variable declared
/// outside the loop is shared, and so is a parameter captured by nested
/// lambdas.
#[test]
fn closures_capture_the_variables_of_their_own_round() {
    let source = r#"
var fs: List<() => String> = []
for i, word in ["a", "b"] {
  fs.Add(() => "{i}{word}")
}
var shared = 0
var k = 0
while k < 2 {
  var round = k * 10
  fs.Add(() => "{round}+{shared}")
  k += 1
}
shared = 5
function Nested(start: Int) () => () => Int {
  return () => {
    start += 1
    return () => start * 100
  }
}
var outer = Nested(1)
var first = outer()
var second = outer()
Console.WriteLine("{fs.Map(f => f())} {first()} {second()}")
"#;
    let (out, failure, _) = run_files(&[(MAIN, source)], Options::default(), Heap::stressed());
    assert_eq!(failure, None);
    assert_eq!(out, "[\"0a\", \"1b\", \"0+5\", \"10+5\"] 300 300\n");
}

/// The listing `bazz run --dump-bytecode` prints, for a program that has
/// a lambda capturing a variable, a loop, a `try` with `finally` and a
/// call. If the compiler changes what it makes, this listing shows how.
#[test]
fn the_bytecode_listing_of_a_small_program() {
    let source = r#"function Count(limit: Int) () => Int {
  var n = 0
  return () => {
    n += limit
    return n
  }
}
var next = Count(2)
for i in 0..2 {
  try {
    Console.WriteLine("{i}: {next()}")
  } finally {
    Console.WriteLine("done")
  }
}
"#;
    let mut result = checked(&[(MAIN, source)]);
    let listing = super::disassemble(&mut result.program, &result.files, Options::default());
    let expected = r#"unit 0: a lambda (main.bazz)
  slots: 0
  captures: slot 0, slot 1
     0  4:10    GetCapture 0
     1  4:5     GetCapture 1
     2  4:5     Swap
     3  4:5     Binary Add
     4  4:5     SetCapture 1
     5  5:12    GetCapture 1
     6  5:12    Return
     7  5:12    Push null
     8  5:12    Return

unit 1: Count (main.bazz)
  parameters: limit in slot 0, in a cell
  slots: 2
     0  2:11    Push 0
     1  2:11    NewCell 1
     2  3:10    Closure unit 0 as () => Int
     3  3:10    Return
     4  3:10    Push null
     5  3:10    Return

unit 2: the script (main.bazz)
  slots: 3
     0  8:18    Push 2
     1  8:12    Call function Count with 1 arguments
     2  8:12    SetGlobal 0
     3  9:10    Push 0
     4  9:13    Push 2
     5  9:13    Binary Range
     6  9:13    IterStart slots 0-1
     7  9:13    IterNext slots 0-1, exit 28
     8  9:13    SetLocal 2
     9  9:13    PushHandler 23
    10  11:25   GetLocal 2
    11  11:25   ToText
    12  11:30   GetGlobal 0
    13  11:30   Call value with 0 arguments
    14  11:30   ToText
    15  11:30   Concat _ ": " _
    16  11:13   Call library Console.WriteLine with 1 arguments
    17  11:13   Pop
    18  11:13   PopHandler
    19  13:23   Concat "done"
    20  13:13   Call library Console.WriteLine with 1 arguments
    21  13:13   Pop
    22  13:13   Jump 27
    23  13:23   Concat "done"
    24  13:13   Call library Console.WriteLine with 1 arguments
    25  13:13   Pop
    26  13:13   Rethrow
    27  13:13   Jump 7
    28  13:13   Push null
    29  13:13   Return
"#;
    assert_eq!(listing, expected);
}

// ----- Type patterns (spec chapter 5, "Type patterns") -----

#[test]
fn a_type_pattern_tests_the_type_a_value_has_while_the_program_runs() {
    let source = r#"
enum Color { Red, Green }
struct Point {
  public x: Int = 0
}
var things: List<Object?> = [1, 2.5, "three", [4], ["five"], Color.Green, new Point { x = 6 }, null]
for t in things {
  var text = t switch {
    Int i => "Int {i}",
    Float f => "Float {f}",
    String s => "String {s.Length}",
    List<Int> xs => "List<Int> {xs[0]}",
    List<String> => "List<String>",
    Color c => "Color {c}",
    Point p => "Point {p.x}",
    null => "null",
    _ => "other"
  }
  Console.WriteLine(text)
}
"#;
    assert_eq!(
        run(source),
        "Int 1\nFloat 2.5\nString 5\nList<Int> 4\nList<String>\nColor Green\nPoint 6\nnull\n"
    );
}

#[test]
fn a_struct_bound_by_a_pattern_is_a_copy() {
    let source = r#"
struct Point {
  public x: Int = 0
}
var o: Object = new Point { x = 1 }
if o is Point p {
  p.x = 2
}
if o is Point q {
  Console.WriteLine(q.x)
}
"#;
    assert_eq!(run(source), "1\n");
}

#[test]
fn classes_interfaces_and_generic_bases_match_through_the_hierarchy() {
    let source = r#"
interface IHolder<T> {
  function Get() T
}
class Box<T> {
  value: T
  public new(value: T) { this.value = value }
}
class IntBox : Box<Int>, IHolder<Int> {
  public new(value: Int) { base(value) }
  public function Get() Int { return 1 }
}
var all: List<Object> = [new IntBox(1), new Box<String>("a"), [1, 2], 3]
for o in all {
  Console.WriteLine("{o is Box<Int>} {o is Box<String>} {o is IHolder<Int>} {o is IEnumerable<Int>} {o is IParsable<Int>}")
}
"#;
    assert_eq!(
        run(source),
        "true false true false false\nfalse true false false false\nfalse false false true false\nfalse false false false true\n"
    );
}

#[test]
fn a_type_parameter_is_tested_with_the_running_type_argument() {
    let source = r#"
function CountOf<T>(values: List<Object>) Int {
  var count = 0
  for v in values {
    if v is T {
      count += 1
    }
  }
  return count
}
var values: List<Object> = [1, "a", 2, "b", "c"]
Console.WriteLine("{CountOf<Int>(values)} {CountOf<String>(values)} {CountOf<List<Int>>(values)}")
"#;
    assert_eq!(run(source), "2 3 0\n");
}

#[test]
fn errors_match_their_class_and_its_bases() {
    let source = r#"
class AppError : Error {
  public new(message: String) { base(message) }
}
var errors: List<Error> = [new AppError("a"), new Error("b")]
for e in errors {
  Console.WriteLine(e switch { AppError app => "app {app.Message}", Error other => "error {other.Message}" })
}
var e, err = try [1][5]
if err is IndexError index {
  Console.WriteLine("index")
}
"#;
    assert_eq!(run(source), "app a\nerror b\nindex\n");
}

#[test]
fn guards_run_in_order_and_bindings_can_be_captured() {
    let source = r#"
var all: List<Object> = [5, -3, "x"]
var later: List<() => String> = []
for o in all {
  var text = o switch {
    Int n when n > 0 => "positive {n}",
    Int n => "other {n}",
    _ => "not a number"
  }
  if o is Int n {
    later.Add(() => "kept {n}")
  }
  Console.WriteLine(text)
}
for f in later {
  Console.WriteLine(f())
}
"#;
    assert_eq!(
        run(source),
        "positive 5\nother -3\nnot a number\nkept 5\nkept -3\n"
    );
}

#[test]
fn an_exception_in_a_guard_points_at_the_guard() {
    let source = "var zero = 0\nvar o: Object = 1\nvar s = o switch {\n  Int n when 10 / zero > n => 1,\n  _ => 2\n}\n";
    let (class, _, line, column) = exception_of(source);
    assert_eq!((class.as_str(), line, column), ("DivideByZeroError", 4, 14));
}

mod collections;
mod streaming;
