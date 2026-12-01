//! Exceptions (spec chapter 10): the `throws` rule (E0071), `throw` alone
//! (E0072), the types a `catch` takes (E0073, E0074), `throws` on an
//! override (E0075), jumps out of `finally` (E0076), and the types of the
//! `try` expression.

use super::type_of;
use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

const READ: &str = "function Read(path: String) String throws {\n  if path == \"\" { throw new Error(\"no path\") }\n  return path\n}\n";

fn with_read(script: &str) -> Vec<&'static str> {
    script_codes(&format!("{READ}{script}"))
}

#[test]
fn a_call_that_can_throw_needs_something_to_handle_it_e0071() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            &format!("{READ}function Load() String {{\n  return Read(\"a\")\n}}\n")
        )]),
        "\
error[E0071]: `Read(...)` can throw, and nothing here handles it
 --> main.bazz:6:10
  |
6 |   return Read(\"a\")
  |          ^^^^^^^^^ `Read` is marked `throws`
  |
  = help: mark `Load` with `throws`, catch it with `try { ... } catch (e: Error) { ... }`, or write `try Read(\"a\")` to get a result
"
    );
}

#[test]
fn what_handles_an_exception() {
    // A function marked `throws` passes it on.
    assert_eq!(
        with_read("function Load() String throws {\n  return Read(\"a\")\n}\n"),
        OK
    );
    // The script passes it on too: it is uncaught.
    assert_eq!(with_read("Console.WriteLine(Read(\"a\"))\n"), OK);
    // A `catch (e: Error)` takes every exception.
    let caught = "function Load() String {\n  try {\n    return Read(\"a\")\n  } catch (e: Error) {\n    return e.Message\n  }\n}\n";
    assert_eq!(with_read(caught), OK);
    // A `try` expression turns it into a value.
    let value = "function Load() String {\n  var text, err = try Read(\"a\")\n  if err != null { return \"\" }\n  return text\n}\n";
    assert_eq!(with_read(value), OK);
    // A result is not a tuple: it cannot be returned as one.
    let returned = "function Load() (String, Error?) {\n  return try Read(\"a\")\n}\n";
    assert_eq!(with_read(returned), ["E0043"]);
}

#[test]
fn a_narrower_catch_or_the_catch_block_itself_does_not_handle_it() {
    let narrow = "function Load() String {\n  try {\n    return Read(\"a\")\n  } catch (e: IndexError) {\n    return \"\"\n  }\n}\n";
    assert_eq!(with_read(narrow), ["E0071"]);
    let in_catch = "function Load() String {\n  try {\n    return \"\"\n  } catch (e: Error) {\n    return Read(\"b\")\n  }\n}\n";
    assert_eq!(with_read(in_catch), ["E0071"]);
    let in_finally = "function Load() {\n  try {\n  } catch (e: Error) {\n  } finally {\n    Read(\"b\")\n  }\n}\n";
    assert_eq!(with_read(in_finally), ["E0071"]);
}

#[test]
fn faults_of_the_library_need_no_throws_but_can_be_caught() {
    let source = "function Third(xs: List<Int>) Int {\n  try {\n    return xs[2]\n  } catch (e: IndexError) {\n    return -1\n  }\n}\nfunction Half(n: Int) Int {\n  return n / 0\n}\n";
    assert_eq!(script_codes(source), OK);
    let source =
        "var e = new IndexError(\"x\")\nvar f: Error = e\nvar m = e.Message\nvar i = e.Inner\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(type_of(source, "new IndexError(\"x\")"), "IndexError");
    assert_eq!(type_of(source, "e.Inner"), "Error?");
}

#[test]
fn a_lambda_throws_when_its_body_does() {
    let source = format!("{READ}var f = (p: String) => Read(p)\nvar g = (p: String) => p.Length\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(
        type_of(&source, "(p: String) => Read(p)"),
        "(String) throws => String"
    );
    assert_eq!(
        type_of(&source, "(p: String) => p.Length"),
        "(String) => Int"
    );
    // Calling the function value then needs handling, as any call does.
    let call = "var f = (p: String) => Read(p)\nfunction Use() {\n  f(\"x\")\n}\n";
    assert_eq!(with_read(call), ["E0071"]);
    // Where a function that does not throw is expected, the lambda may not.
    let expected = "var g: (String) => String = p => Read(p)\n";
    assert_eq!(with_read(expected), ["E0071"]);
    // A lambda marked `throws` does not fit there.
    let marked = "var g: (String) => String = (p: String) throws => Read(p)\n";
    assert_eq!(with_read(marked), ["E0043"]);
    // A lambda that does not throw fits where one that may is expected.
    let fits = "var h: (String) throws => String = p => p\n";
    assert_eq!(with_read(fits), OK);
    // A function marked `throws`, as a value, has a type that throws.
    assert_eq!(with_read("var r: (String) throws => String = Read\n"), OK);
    assert_eq!(with_read("var r: (String) => String = Read\n"), ["E0043"]);
}

#[test]
fn a_library_method_throws_when_the_function_it_is_given_does() {
    let throwing =
        "function All(paths: List<String>) List<String> {\n  return paths.Map(p => Read(p))\n}\n";
    assert_eq!(with_read(throwing), ["E0071"]);
    let message = rendered(&[("main.bazz", &format!("{READ}{throwing}"))]);
    assert!(
        message.contains("the function given to `Map` can throw"),
        "{message}"
    );
    let named = "function All(paths: List<String>) List<String> {\n  return paths.Map(Read)\n}\n";
    assert_eq!(with_read(named), ["E0071"]);
    let quiet =
        "function All(paths: List<String>) List<Int> {\n  return paths.Map(p => p.Length)\n}\n";
    assert_eq!(with_read(quiet), OK);
}

#[test]
fn throw_needs_an_error_and_the_same_handling_as_a_call() {
    assert_eq!(script_codes("throw new Error(\"stop\")\n"), OK);
    assert_eq!(script_codes("throw new SwitchError(\"stop\")\n"), OK);
    assert_eq!(script_codes("throw \"stop\"\n"), ["E0043"]);
    assert_eq!(
        script_codes("function F() {\n  throw new Error(\"stop\")\n}\n"),
        ["E0071"]
    );
    assert_eq!(
        rendered(&[("main.bazz", "throw 3\n")]),
        "\
error[E0043]: an Int is thrown, but only an Error can be
 --> main.bazz:1:7
  |
1 | throw 3
  |       ^ `3` is an Int
  |
  = help: throw an Error, such as `throw new Error(\"...\")`, or one of its classes, such as `IndexError`
"
    );
}

#[test]
fn throw_alone_throws_again_only_inside_catch_e0072() {
    let again = "function F() throws {\n  try {\n  } catch (e: IndexError) {\n    throw\n  }\n}\n";
    assert_eq!(script_codes(again), OK);
    assert_eq!(
        rendered(&[("main.bazz", "function F() throws {\n  throw\n}\n")]),
        "\
error[E0072]: `throw` alone is used outside a `catch` block
 --> main.bazz:2:3
  |
2 |   throw
  |   ^^^^^ there is no caught exception to throw again
  |
  = help: throw an Error: `throw new Error(\"...\")`; `throw` alone works only inside `catch`
"
    );
    // Throwing again is throwing: it needs handling like any `throw`.
    let unhandled = "function F() {\n  try {\n  } catch (e: Error) {\n    throw\n  }\n}\n";
    assert_eq!(script_codes(unhandled), ["E0071"]);
}

#[test]
fn a_catch_takes_an_error_class_e0073() {
    assert_eq!(
        rendered(&[("main.bazz", "try {\n} catch (e: String) {\n}\n")]),
        "\
error[E0073]: `catch` names a String, which is not an Error
 --> main.bazz:2:13
  |
2 | } catch (e: String) {
  |             ^^^^^^ only an Error, or one of its classes, can be thrown
  |
  = help: catch `Error`, or one of its classes, such as `IndexError`
"
    );
    assert_eq!(script_codes("try {\n} catch (e: Error?) {\n}\n"), ["E0073"]);
    // The name is the exception, of the type caught.
    let source = "try {\n} catch (e: IndexError) {\n  Console.WriteLine(e.Message)\n} catch (_: Error) {\n}\n";
    assert_eq!(script_codes(source), OK);
}

#[test]
fn a_catch_after_one_that_takes_its_type_is_e0074() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            "try {\n} catch (e: Error) {\n} catch (e: IndexError) {\n}\n"
        )]),
        "\
error[E0074]: this `catch` of IndexError can never run
 --> main.bazz:3:13
  |
3 | } catch (e: IndexError) {
  |             ^^^^^^^^^^ an earlier `catch (Error)` already takes every IndexError
  |
  = help: put the more specific `catch` first, or remove this one
"
    );
    assert_eq!(
        script_codes("try {\n} catch (e: IndexError) {\n} catch (f: IndexError) {\n}\n"),
        ["E0074"]
    );
    assert_eq!(
        script_codes("try {\n} catch (e: IndexError) {\n} catch (f: Error) {\n}\n"),
        OK
    );
}

#[test]
fn an_override_may_drop_throws_but_not_add_it_e0075() {
    let base = "class Store {\n  public function Load() String throws { return \"\" }\n  public function Name() String { return \"\" }\n}\n";
    let drops =
        "class Memory : Store {\n  public override function Load() String { return \"m\" }\n}\n";
    assert_eq!(script_codes(&format!("{base}{drops}")), OK);
    let adds = "class Disk : Store {\n  public override function Name() String throws { return \"d\" }\n}\n";
    assert_eq!(
        rendered(&[("main.bazz", &format!("{base}{adds}"))]),
        "\
error[E0075]: `Name` is marked `throws`, but `Store.Name` is not
 --> main.bazz:6:42
  |
6 |   public override function Name() String throws { return \"d\" }
  |                                          ^^^^^^ code that calls `Store.Name` does not expect an exception
  |
  = help: remove `throws` and handle the exception inside `Name`, or mark `Store.Name` `throws` too
"
    );
    let interface = "interface INamed {\n  function Name() String\n}\nclass Disk : INamed {\n  public function Name() String throws { return \"d\" }\n}\n";
    assert_eq!(script_codes(interface), ["E0075"]);
    let allowed = "interface IStore {\n  function Load() String throws\n}\nclass Disk : IStore {\n  public function Load() String throws { return \"d\" }\n}\n";
    assert_eq!(script_codes(allowed), OK);
    let to_string =
        "class P {\n  public override function ToString() String throws { return \"p\" }\n}\n";
    assert_eq!(script_codes(to_string), ["E0075"]);
}

#[test]
fn nothing_jumps_out_of_finally_e0076() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            "function F() Int {\n  try {\n  } finally {\n    return 1\n  }\n  return 0\n}\n"
        )]),
        "\
error[E0076]: `return` cannot leave a `finally` block
 --> main.bazz:4:5
  |
4 |     return 1
  |     ^^^^^^^^ this would jump out of the `finally`
  |
  = help: a `finally` always runs to its end; move this out of the `finally`
"
    );
    let jumps = "for i in 0..3 {\n  try {\n  } finally {\n    break\n  }\n}\nwhile true {\n  try {\n  } finally {\n    continue\n  }\n}\n";
    assert_eq!(script_codes(jumps), ["E0076", "E0076"]);
    let inner_loop = "try {\n} finally {\n  for i in 0..3 {\n    if i == 1 { break }\n  }\n}\n";
    assert_eq!(script_codes(inner_loop), OK);
}

#[test]
fn the_try_expression_gives_a_result() {
    let source = format!("{READ}function Pair() (Int, String) throws {{ return 1, \"a\" }}\nfunction Save() throws {{ }}\nvar a = 1\nvar b = 0\nvar q, err = try a / b\nvar r = try Read(\"x\")\nvar s = try Pair()\nvar v = try Save()\nvar u = try r\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "try a / b"), "(Int, Error)");
    assert_eq!(type_of(&source, "try Read(\"x\")"), "(String, Error)");
    assert_eq!(type_of(&source, "try Pair()"), "(Int, String, Error)");
    assert_eq!(type_of(&source, "try Save()"), "Error?");
    // A result stays the same result: reading it cannot throw.
    assert_eq!(type_of(&source, "try r"), "(String, Error)");
}

#[test]
fn the_try_expression_is_a_result_like_any_other() {
    // `throw err` passes it on, the value waits for its Error to be
    // checked.
    let passed = "function Load() String throws {\n  var text, err = try Read(\"a\")\n  if err != null { throw err }\n  return text\n}\n";
    assert_eq!(with_read(passed), OK);
    assert_eq!(with_read("var n = (try Read(\"a\")).OrElse(\"\")\n"), OK);
    assert_eq!(
        with_read("var text, err = try Read(\"a\")\nConsole.WriteLine(text)\n"),
        ["E0037"]
    );
    assert_eq!(with_read("try Read(\"a\")\n"), ["E0012"]);
    assert_eq!(with_read("_ = try Read(\"a\")\n"), OK);
}

#[test]
fn a_constructor_marked_throws() {
    let file = "class File {\n  public new(path: String) throws {\n    if path == \"\" { throw new Error(\"no path\") }\n  }\n}\n";
    assert_eq!(
        script_codes(&format!("{file}var f = new File(\"a\")\n")),
        OK
    );
    assert_eq!(
        script_codes(&format!(
            "{file}function Open() File {{\n  return new File(\"a\")\n}}\n"
        )),
        ["E0071"]
    );
    // `base(...)` of one needs `throws`, even inside a `try`.
    let base = "class Log : File {\n  public new() {\n    try {\n      base(\"log\")\n    } catch (e: Error) {\n    }\n  }\n}\n";
    assert_eq!(script_codes(&format!("{file}{base}")), ["E0071"]);
    let marked = "class Log : File {\n  public new() throws {\n    base(\"log\")\n  }\n}\n";
    assert_eq!(script_codes(&format!("{file}{marked}")), OK);
    // A base constructor that takes nothing runs by itself.
    let empty = "class Socket {\n  public new() throws { }\n}\n";
    let quiet = "class Tcp : Socket {\n  public new() { }\n}\n";
    assert_eq!(script_codes(&format!("{empty}{quiet}")), ["E0071"]);
    assert_eq!(
        script_codes(&format!("{empty}class Udp : Socket {{ }}\n")),
        ["E0071"]
    );
    let loud = "class Tcp : Socket {\n  public new() throws { }\n}\n";
    assert_eq!(script_codes(&format!("{empty}{loud}")), OK);
}

#[test]
fn initial_values_and_accessors_cannot_throw() {
    let field = "class Config {\n  path: String = Read(\"a\")\n}\n";
    assert_eq!(with_read(field), ["E0071"]);
    let getter = "class Config {\n  public Path: String => Read(\"a\")\n}\n";
    let message = rendered(&[("main.bazz", &format!("{READ}{getter}"))]);
    assert!(message.contains("error[E0071]"), "{message}");
    assert!(!message.contains("help: mark"), "{message}");
}

#[test]
fn a_try_statement_and_throw_leave_like_return() {
    let source = "function F(s: String?) Int {\n  if s == null {\n    try {\n      return 0\n    } finally {\n    }\n  }\n  return s.Length\n}\n";
    assert_eq!(script_codes(source), OK);
}

#[test]
fn or_throw_gives_the_value() {
    let source = "var n = (try Int.Parse(\"4\")).OrThrow(\"bad\")\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        type_of(source, "(try Int.Parse(\"4\")).OrThrow(\"bad\")"),
        "Int"
    );
}

const CONFIG: &str = "class ConfigError : Error {\n  public readonly path: String\n  public new(path: String) {\n    base(\"bad config: {path}\")\n    this.path = path\n  }\n}\nclass SlotError : IndexError {\n  public new(slot: Int) { base(\"slot {slot}\") }\n}\n";

fn with_config(script: &str) -> Vec<&'static str> {
    script_codes(&format!("{CONFIG}{script}"))
}

#[test]
fn a_class_of_your_own_may_derive_from_error() {
    let source = format!("{CONFIG}var e = new ConfigError(\"a\")\nvar f: Error = e\nvar g: IndexError = new SlotError(1)\nvar m = e.Message\nvar i = e.Inner\nvar p = e.path\nthrow e\n");
    assert_eq!(script_codes(&source), OK);
    assert_eq!(type_of(&source, "e.Message"), "String");
    assert_eq!(type_of(&source, "e.Inner"), "Error?");
    // It is a value like any Error: stored, returned, carried in a tuple.
    assert_eq!(
        with_config("function Load() (Int, Error) {\n  return 0, new ConfigError(\"x\")\n}\n"),
        OK
    );
    // A class that does not derive from Error cannot be thrown.
    assert_eq!(
        script_codes("class Plain { }\nthrow new Plain()\n"),
        ["E0043"]
    );
}

#[test]
fn a_catch_takes_your_classes_by_their_bases() {
    let source = "try {\n} catch (e: SlotError) {\n  Console.WriteLine(e.Message)\n} catch (e: IndexError) {\n} catch (e: ConfigError) {\n  Console.WriteLine(e.path)\n} catch (e: Error) {\n}\n";
    assert_eq!(with_config(source), OK);
    let late = "try {\n} catch (e: IndexError) {\n} catch (e: SlotError) {\n}\n";
    assert_eq!(with_config(late), ["E0074"]);
    let plain = "class Plain { }\ntry {\n} catch (e: Plain) {\n}\n";
    assert_eq!(script_codes(plain), ["E0073"]);
}

#[test]
fn the_constructor_of_error_takes_its_message() {
    // Error's constructor takes a message, so it never runs by itself.
    assert_eq!(script_codes("class Bare : Error { }\n"), ["E0059"]);
    assert_eq!(
        script_codes("class Quiet : Error {\n  public new() { }\n}\n"),
        ["E0059"]
    );
    assert_eq!(
        script_codes("class Wrong : Error {\n  public new() { base(3) }\n}\n"),
        ["E0043"]
    );
    // `base.Message` reads the member of Error.
    let base = "class Loud : Error {\n  public new() { base(\"x\") }\n  public function Shout() String { return base.Message.Upper() }\n}\n";
    assert_eq!(script_codes(base), OK);
}

#[test]
fn only_a_class_may_derive_from_error() {
    assert_eq!(script_codes("struct Point : Error { }\n"), ["E0042"]);
    assert_eq!(script_codes("interface IFail : Error { }\n"), ["E0042"]);
    assert_eq!(
        script_codes("interface INamed { }\nclass Odd : INamed, Error {\n  public new() { base(\"x\") }\n}\n"),
        ["E0042", "E0048"]
    );
}
