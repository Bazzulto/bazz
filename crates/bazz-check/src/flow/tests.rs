//! Tests for phase D: definite assignment (E0013), the fields a
//! constructor leaves unset (E0013, E0068), missing returns (E0078),
//! `break` and `continue` outside a loop (E0079) and `defer` in the script
//! (E0080), and the variables of patterns read where the test may be
//! false (E0085). Most tests are a small script and the codes it gets.

use crate::tests::{codes, rendered, script_codes};

const OK: [&str; 0] = [];

/// The codes for `body` as the body of `function F(c: Bool, xs: List<Int>) Int`.
fn in_function(body: &str) -> Vec<&'static str> {
    script_codes(&format!(
        "function F(c: Bool, xs: List<Int>) Int {{\n{body}\n}}\nfunction Risky() throws {{ }}\n"
    ))
}

// ----- E0013: a variable read before it is assigned -----

#[test]
fn a_variable_read_before_any_assignment_is_e0013() {
    assert_eq!(
        script_codes("var limit: Int\nConsole.WriteLine(limit)\n"),
        ["E0013"]
    );
    assert_eq!(
        script_codes("var limit: Int\nlimit = 3\nConsole.WriteLine(limit)\n"),
        OK
    );
    // `+=` reads the variable first.
    assert_eq!(script_codes("var n: Int\nn += 1\n"), ["E0013"]);
    // A variable with a value, a parameter, a `for` variable and a
    // destructured name always have one.
    assert_eq!(
        in_function(
            "var a = 1\nvar q, err = try Int.Parse(\"1\")\nfor x in xs { a += x }\nreturn a"
        ),
        OK
    );
}

#[test]
fn the_message_follows_the_style_guide() {
    let text = rendered(&[("main.bazz", "var name: String\nConsole.WriteLine(name)\n")]);
    assert!(text.contains("error[E0013]: `name` is read before it is assigned"));
    assert!(text.contains("`name` has no value yet"));
    assert!(text.contains(
        "help: assign it first, for example `name = \"\"`, or declare it with a value: `var name = \"\"`"
    ));
}

#[test]
fn one_mistake_is_reported_once() {
    assert_eq!(
        script_codes("var n: Int\nConsole.WriteLine(n)\nConsole.WriteLine(n)\n"),
        ["E0013"]
    );
}

#[test]
fn if_needs_both_branches_to_assign() {
    let both = "var c = true\nvar label: String\nif c { label = \"big\" } else { label = \"small\" }\nConsole.WriteLine(label)\n";
    assert_eq!(script_codes(both), OK);
    let one =
        "var c = true\nvar label: String\nif c { label = \"big\" }\nConsole.WriteLine(label)\n";
    assert_eq!(script_codes(one), ["E0013"]);
    let chain = "var n = 2\nvar label: String\nif n == 1 { label = \"a\" } else if n == 2 { label = \"b\" } else { label = \"c\" }\nConsole.WriteLine(label)\n";
    assert_eq!(script_codes(chain), OK);
    let open_chain = "var n = 2\nvar label: String\nif n == 1 { label = \"a\" } else if n == 2 { label = \"b\" }\nConsole.WriteLine(label)\n";
    assert_eq!(script_codes(open_chain), ["E0013"]);
}

#[test]
fn a_branch_that_leaves_does_not_reach_the_join() {
    assert_eq!(
        in_function("var n: Int\nif c { n = 1 } else { return 0 }\nreturn n"),
        OK
    );
    assert_eq!(
        in_function("var n: Int\nif c { throw new Error(\"no\") }\nn = 1\nreturn n"),
        ["E0071"]
    );
    assert_eq!(
        in_function("var n: Int\nfor x in xs {\n  var m: Int\n  if x > 0 { m = x } else { continue }\n  n = m\n}\nreturn 0"),
        OK
    );
}

#[test]
fn a_loop_body_may_run_zero_times() {
    assert_eq!(
        in_function("var n: Int\nfor x in xs { n = x }\nreturn n"),
        ["E0013"]
    );
    assert_eq!(
        in_function("var n: Int\nwhile c { n = 1 }\nreturn n"),
        ["E0013"]
    );
    // Inside the body, what the body assigned before is known.
    assert_eq!(
        in_function("for x in xs {\n  var n: Int\n  n = x\n  Console.WriteLine(n)\n}\nreturn 0"),
        OK
    );
}

#[test]
fn while_true_ends_only_with_break() {
    assert_eq!(
        in_function("var n: Int\nwhile true {\n  if c {\n    n = 1\n    break\n  }\n}\nreturn n"),
        OK
    );
    assert_eq!(
        in_function("var n: Int\nwhile true {\n  if c { break }\n  n = 1\n}\nreturn n"),
        ["E0013"]
    );
    // `while true` without `break` never ends: no return is needed after.
    assert_eq!(in_function("while true {\n  if c { return 1 }\n}"), OK);
}

#[test]
fn a_new_round_makes_a_new_variable() {
    assert_eq!(
        in_function("for x in xs {\n  var n: Int\n  if x == 0 { n = 1 }\n  Console.WriteLine(n)\n}\nreturn 0"),
        ["E0013"]
    );
}

#[test]
fn a_catch_starts_from_before_the_try() {
    let assigned_in_try = "var n: Int\ntry {\n  n = 1\n  Risky()\n} catch (e: Error) {\n  Console.WriteLine(n)\n}\nreturn 0";
    assert_eq!(in_function(assigned_in_try), ["E0013"]);
    let both = "var n: Int\ntry {\n  Risky()\n  n = 1\n} catch (e: Error) {\n  n = 2\n}\nreturn n";
    assert_eq!(in_function(both), OK);
    let only_try = "var n: Int\ntry {\n  Risky()\n  n = 1\n} catch (e: Error) {\n  Console.WriteLine(e)\n}\nreturn n";
    assert_eq!(in_function(only_try), ["E0013"]);
    let catch_leaves =
        "var n: Int\ntry {\n  Risky()\n  n = 1\n} catch (e: Error) {\n  return 0\n}\nreturn n";
    assert_eq!(in_function(catch_leaves), OK);
}

#[test]
fn a_finally_runs_on_every_path() {
    // What the `finally` assigns is assigned after the statement.
    let assigns =
        "var n: Int\ntry {\n  Risky()\n} catch (e: Error) {\n} finally {\n  n = 1\n}\nreturn n";
    assert_eq!(in_function(assigns), OK);
    // The `finally` itself starts from before the `try`.
    let reads = "var n: Int\ntry {\n  n = 1\n  Risky()\n} catch (e: Error) {\n  n = 2\n} finally {\n  Console.WriteLine(n)\n}\nreturn 0";
    assert_eq!(in_function(reads), ["E0013"]);
    // A `break` through a `finally` gets what the `finally` assigns.
    let after_break =
        "var n: Int\nwhile true {\n  try {\n    break\n  } finally {\n    n = 1\n  }\n}\nreturn n";
    assert_eq!(in_function(after_break), OK);
    let without_finally = "var n: Int\nwhile true {\n  try {\n    break\n  } catch (e: Error) {\n  }\n  n = 1\n}\nreturn n";
    assert_eq!(in_function(without_finally), ["E0013"]);
}

#[test]
fn a_try_expression_and_a_switch_do_not_assign() {
    let program = "enum Side { Left, Right }\nvar n: Int\nvar side = Side.Left\nvar text = side switch { Side.Left => \"l\", Side.Right => \"r\" }\nvar q, err = try Int.Parse(text)\nConsole.WriteLine(n)\n";
    assert_eq!(script_codes(program), ["E0013"]);
    let read_in_arm = "enum Side { Left, Right }\nvar n: Int\nvar side = Side.Left\nvar text = side switch { Side.Left => \"{n}\", _ => \"r\" }\n";
    assert_eq!(script_codes(read_in_arm), ["E0013"]);
}

#[test]
fn a_lambda_needs_what_it_reads_assigned_where_it_is_made() {
    let early = "var n: Int\nvar f = () => n + 1\nn = 2\nConsole.WriteLine(f())\n";
    assert_eq!(script_codes(early), ["E0013"]);
    let text = rendered(&[("main.bazz", early)]);
    assert!(text.contains("`n` has no value yet where this lambda is made"));
    let late = "var n: Int\nn = 2\nvar f = () => n + 1\nConsole.WriteLine(f())\n";
    assert_eq!(script_codes(late), OK);
    // What a lambda assigns is not known after it: it may never run.
    let assigns = "var n: Int\nvar f = () => {\n  n = 1\n}\nf()\nConsole.WriteLine(n)\n";
    assert_eq!(script_codes(assigns), ["E0013"]);
    // A lambda's own variables follow the same rule inside it.
    let own = "var f = () => {\n  var m: Int\n  Console.WriteLine(m)\n}\n";
    assert_eq!(script_codes(own), ["E0013"]);
}

#[test]
fn a_constructor_reads_fields_at_run_time() {
    // A field read before it is set is an UnsetFieldError while the
    // program runs (spec chapter 6), not a compile-time rule.
    let class = "class C {\n  n: Int\n  public new() {\n    Console.WriteLine(n)\n    n = 1\n  }\n}\nvar c = new C()\n";
    assert_eq!(script_codes(class), OK);
}

// ----- E0013 at `new`, and E0068: fields a constructor leaves unset -----

#[test]
fn new_needs_every_field_set_on_every_path() {
    let class = |body: &str| {
        script_codes(&format!(
            "class Point {{\n  x: Int\n  y: Int = 0\n  public new(c: Bool) {{\n{body}\n  }}\n}}\nvar p = new Point(true)\n"
        ))
    };
    assert_eq!(class("    x = 1"), OK);
    assert_eq!(class("    this.x = 1"), OK);
    assert_eq!(class("    if c { x = 1 } else { x = 2 }"), OK);
    assert_eq!(class("    if c { x = 1 }"), ["E0013"]);
    assert_eq!(class("    if c { return }\n    x = 1"), ["E0013"]);
    assert_eq!(class("    Console.WriteLine(c)"), ["E0013"]);
    // A lambda that sets it may never run.
    assert_eq!(
        class("    var f = () => {\n      x = 1\n    }\n    f()"),
        ["E0013"]
    );
}

#[test]
fn a_class_without_a_constructor_sets_nothing() {
    let program = "class Point {\n  public x: Int\n  public y: Int\n}\nvar p = new Point()\n";
    assert_eq!(script_codes(program), ["E0013"]);
    let text = rendered(&[("main.bazz", program)]);
    assert!(text.contains("error[E0013]: `new Point()` can leave `x` and `y` without a value"));
    assert!(text.contains("Point has no constructor, so nothing sets them"));
    assert!(text.contains("`new Point { x = ... }`"));
    // An initializer finishes the job: then what it must list is E0068.
    let listed = "class Point {\n  public x: Int\n  public y: Int\n}\nvar p = new Point { x = 1, y = 2 }\nvar q = new Point { x = 1 }\n";
    assert_eq!(script_codes(listed), ["E0068"]);
}

#[test]
fn a_throwing_constructor_makes_no_object() {
    // A path that throws makes no object, so it may leave a field unset.
    let class = "class File {\n  path: String\n  public new(path: String) throws {\n    if path == \"\" { throw new Error(\"no path\") }\n    this.path = path\n  }\n}\nvar f, err = try new File(\"a\")\n";
    assert_eq!(script_codes(class), OK);
    // A `return` makes it, unset field and all.
    let early = "class File {\n  path: String\n  public new(path: String) {\n    if path == \"\" { return }\n    this.path = path\n  }\n}\nvar f = new File(\"a\")\n";
    assert_eq!(script_codes(early), ["E0013"]);
}

#[test]
fn e0068_follows_the_paths_of_the_constructor() {
    let class = "class Box {\n  public n: Int\n  public new() {\n    var c = true\n    if c { n = 1 }\n  }\n}\nvar b = new Box { }\n";
    assert_eq!(script_codes(class), ["E0068"]);
    let sets = "class Box {\n  public n: Int\n  public new() { n = 1 }\n}\nvar b = new Box { }\nvar c = new Box()\n";
    assert_eq!(script_codes(sets), OK);
}

#[test]
fn the_constructor_chosen_is_the_one_checked() {
    let program = "class P {\n  x: Int\n  public new() { x = 0 }\n  public new(c: Bool) { }\n}\nvar a = new P()\nvar b = new P(true)\n";
    assert_eq!(script_codes(program), ["E0013"]);
    let text = rendered(&[("main.bazz", program)]);
    assert!(text.contains("7 | var b = new P(true)"));
}

#[test]
fn a_class_in_another_file_is_checked_at_new() {
    let found = codes(&[
        ("main.bazz", "import Shapes\nvar c = new Circle()\n"),
        (
            "Shapes/Circle.bazz",
            "namespace Shapes\npublic class Circle {\n  radius: Float\n}\n",
        ),
    ]);
    assert_eq!(found, ["E0013"]);
}

// ----- E0078: a missing return -----

#[test]
fn a_function_with_a_result_returns_on_every_path() {
    assert_eq!(in_function("return 1"), OK);
    assert_eq!(in_function("Console.WriteLine(c)"), ["E0078"]);
    assert_eq!(in_function("if c { return 1 }"), ["E0078"]);
    assert_eq!(in_function("if c { return 1 } else { return 2 }"), OK);
    assert_eq!(
        script_codes(
            "function F(c: Bool) Int throws {\n  if c { return 1 }\n  throw new Error(\"no\")\n}\n"
        ),
        OK
    );
    assert_eq!(in_function("for x in xs { return x }"), ["E0078"]);
    assert_eq!(in_function("while c { return 1 }"), ["E0078"]);
    // A function that returns nothing may end anywhere.
    assert_eq!(
        script_codes("function Log(c: Bool) {\n  if c { return }\n  Console.WriteLine(c)\n}\n"),
        OK
    );
}

#[test]
fn try_catch_and_finally_can_all_return() {
    assert_eq!(
        in_function("try {\n  Risky()\n  return 1\n} catch (e: Error) {\n  return 2\n}"),
        OK
    );
    assert_eq!(
        in_function(
            "try {\n  Risky()\n  return 1\n} catch (e: Error) {\n  Console.WriteLine(e)\n}"
        ),
        ["E0078"]
    );
    assert_eq!(
        script_codes("function F() Int throws {\n  try {\n    return 1\n  } finally {\n    Console.WriteLine(\"done\")\n  }\n}\n"),
        OK
    );
}

#[test]
fn the_missing_return_message_points_at_the_closing_brace() {
    let text = rendered(&[(
        "main.bazz",
        "function Half(n: Int) Int {\n  if n > 0 { return n / 2 }\n}\n",
    )]);
    assert!(text.contains("error[E0078]: `Half` does not return a value on every path"));
    assert!(text.contains("3 | }\n  | ^ a path reaches this `}` without a `return`"));
    assert!(text.contains("help: return an Int at the end of every path"));
}

#[test]
fn lambdas_and_getters_return_on_every_path() {
    assert_eq!(
        script_codes("var f = (c: Bool) Int => {\n  if c { return 1 }\n}\n"),
        ["E0078"]
    );
    assert_eq!(
        script_codes("var f = (c: Bool) => {\n  if c { return 1 }\n  return 2\n}\n"),
        OK
    );
    // A lambda that returns nothing may end anywhere.
    assert_eq!(
        script_codes("var f = (c: Bool) => {\n  Console.WriteLine(c)\n}\n"),
        OK
    );
    assert_eq!(
        script_codes("class C {\n  public N: Int {\n    get { Console.WriteLine(1) }\n  }\n}\n"),
        ["E0078"]
    );
    assert_eq!(
        script_codes(
            "class C {\n  n: Int = 0\n  public N: Int {\n    get { return n }\n    set { n = value }\n  }\n}\n"
        ),
        OK
    );
}

#[test]
fn methods_of_classes_and_enums_return_on_every_path() {
    assert_eq!(
        script_codes("class C {\n  public function F() Int { }\n}\n"),
        ["E0078"]
    );
    assert_eq!(
        script_codes("enum Side {\n  Left,\n  Right\n\n  public function Name() String { }\n}\n"),
        ["E0078"]
    );
}

// ----- E0079 and E0080 -----

#[test]
fn break_and_continue_need_a_loop_e0079() {
    assert_eq!(script_codes("break\n"), ["E0079"]);
    assert_eq!(script_codes("function F() {\n  continue\n}\n"), ["E0079"]);
    assert_eq!(
        script_codes("for i in 0..3 {\n  if i == 1 { continue }\n  break\n}\n"),
        OK
    );
    // A lambda is a function of its own: the loop around it is not its own.
    let lambda = "for i in 0..3 {\n  var f = () => {\n    break\n  }\n}\n";
    assert_eq!(script_codes(lambda), ["E0079"]);
    let text = rendered(&[("main.bazz", lambda)]);
    assert!(text.contains("error[E0079]: `break` is not inside a loop"));
    assert!(text.contains("a lambda is a function of its own"));
    // A jump out of a `finally` is E0076 alone.
    assert_eq!(script_codes("try {\n} finally {\n  break\n}\n"), ["E0076"]);
}

#[test]
fn defer_belongs_to_a_function_e0080() {
    assert_eq!(script_codes("defer Console.WriteLine(1)\n"), ["E0080"]);
    assert_eq!(
        script_codes(
            "function F() {\n  defer Console.WriteLine(1)\n}\nvar f = () => {\n  defer Console.WriteLine(2)\n}\n"
        ),
        OK
    );
    let text = rendered(&[("main.bazz", "defer Console.WriteLine(1)\n")]);
    assert!(text.contains("error[E0080]: `defer` is used outside a function"));
}

// ----- W0012: unreachable code -----

#[test]
fn the_first_statement_no_path_reaches_is_w0012() {
    assert_eq!(in_function("return 1\nConsole.WriteLine(c)"), ["W0012"]);
    // Only the first one: the rest is unreachable for the same reason.
    assert_eq!(
        in_function("return 1\nConsole.WriteLine(c)\nConsole.WriteLine(c)"),
        ["W0012"]
    );
    assert_eq!(
        script_codes(
            "function F() throws {\n  throw new Error(\"no\")\n  Console.WriteLine(1)\n}\n"
        ),
        ["W0012"]
    );
    assert_eq!(
        script_codes("for i in 0..3 {\n  break\n  Console.WriteLine(i)\n}\nwhile true {\n  continue\n  Console.WriteLine(1)\n}\n"),
        ["W0012", "W0012"]
    );
    assert_eq!(
        in_function("if c { return 1 } else { return 2 }\nConsole.WriteLine(c)"),
        ["W0012"]
    );
    // A program with W0012 still runs: it is a warning.
    assert_eq!(in_function("if c { return 1 }\nreturn 2"), OK);
}

#[test]
fn an_endless_while_true_ends_the_path() {
    assert_eq!(
        script_codes("while true {\n  Console.WriteLine(1)\n}\nConsole.WriteLine(2)\n"),
        ["W0012"]
    );
    let text = rendered(&[(
        "main.bazz",
        "while true {\n  Console.WriteLine(1)\n}\nConsole.WriteLine(2)\n",
    )]);
    assert!(text.contains("warning[W0012]: this code is never reached"));
    assert!(text.contains("no path gets past the `while true`, which has no `break`, before it"));
    // With a `break`, the code after it runs.
    assert_eq!(
        script_codes("while true {\n  break\n}\nConsole.WriteLine(2)\n"),
        OK
    );
}

#[test]
fn a_jump_out_of_a_finally_gets_e0076_alone() {
    let program = "function F() Int {\n  try {\n  } finally {\n    return 1\n  }\n  return 0\n}\n";
    assert_eq!(script_codes(program), ["E0076"]);
}

// ----- E0013: script variables read from declarations -----

#[test]
fn a_function_cannot_count_on_a_script_variable_without_a_value() {
    let program = "var limit: Int\nlimit = 3\nfunction F() Int {\n  return limit\n}\nConsole.WriteLine(F())\n";
    assert_eq!(script_codes(program), ["E0013"]);
    let text = rendered(&[("main.bazz", program)]);
    assert!(text.contains("`limit` is a variable of the script with no value where it is declared"));
    assert!(text.contains("declare it with a value, `var limit = 0`"));
    // Declared with a value, it is fine; and so is a function that
    // assigns it before it reads it.
    let with_value = "var limit = 3\nfunction F() Int {\n  return limit\n}\n";
    assert_eq!(script_codes(with_value), OK);
    let assigns = "var limit: Int\nfunction F() Int {\n  limit = 1\n  return limit\n}\n";
    assert_eq!(script_codes(assigns), OK);
    // Methods, lambdas inside them, and field values too.
    let class = "var limit: Int\nlimit = 3\nclass C {\n  n: Int = limit\n  public function F() () => Int {\n    return () => limit\n  }\n}\n";
    assert_eq!(script_codes(class), ["E0013", "E0013"]);
}

// ----- E0013 at `base(...)` -----

#[test]
fn base_must_not_leave_a_field_of_the_base_unset() {
    let base =
        "class Base {\n  x: Int\n  public new() { }\n  public new(x: Int) { this.x = x }\n}\n";
    let explicit = format!("{base}class D : Base {{\n  public new() {{ base() }}\n}}\n");
    assert_eq!(script_codes(&explicit), ["E0013"]);
    let text = rendered(&[("main.bazz", &explicit)]);
    assert!(text.contains("error[E0013]: `base(...)` can leave `x` without a value"));
    let chosen = format!("{base}class D : Base {{\n  public new() {{ base(1) }}\n}}\n");
    assert_eq!(script_codes(&chosen), OK);
    // With no `base(...)`, the constructor that takes nothing runs.
    let implicit = format!("{base}class D : Base {{\n  public new() {{ }}\n}}\n");
    assert_eq!(script_codes(&implicit), ["E0013"]);
    let text = rendered(&[("main.bazz", &implicit)]);
    assert!(text.contains("the constructor of Base that runs here can leave `x` without a value"));
    assert!(text.contains("7 |   public new() { }"));
    // A class with no constructor runs it too: reported at its name.
    let none = "class Base {\n  x: Int\n}\nclass D : Base { }\n";
    assert_eq!(script_codes(none), ["E0013"]);
    // An abstract base is checked as well: it is built through `base`.
    let abstract_base =
        "abstract class Base {\n  x: Int\n}\nclass D : Base {\n  public new() { }\n}\n";
    assert_eq!(script_codes(abstract_base), ["E0013"]);
}

// ----- auto properties count as fields -----

#[test]
fn an_auto_property_is_a_hidden_field() {
    let class = |constructor: &str, made: &str| {
        script_codes(&format!(
            "class Person {{\n  public Age: Int {{ get; set; }}\n  public Born: Int {{ get; }}\n  public Decade: Int => Born / 10\n{constructor}}}\n{made}\n"
        ))
    };
    assert_eq!(
        class(
            "  public new() {\n    Age = 1\n    this.Born = 2\n  }\n",
            "var p = new Person()"
        ),
        OK
    );
    assert_eq!(
        class(
            "  public new() {\n    Age = 1\n  }\n",
            "var p = new Person()"
        ),
        ["E0013"]
    );
    assert_eq!(class("", "var p = new Person { Age = 1 }"), ["E0068"]);
    let text = rendered(&[(
        "main.bazz",
        "class Person {\n  public Age: Int { get; set; }\n}\nvar p = new Person()\n",
    )]);
    assert!(text.contains("`new Person()` can leave `Age` without a value"));
}

// ----- E0085: a pattern's variable where its test may be false -----

/// The codes for `body` as the body of `function G(o: Object, p: Object)`.
fn with_objects(body: &str) -> Vec<&'static str> {
    script_codes(&format!(
        "function G(o: Object, p: Object) {{\n{body}\n}}\n"
    ))
}

#[test]
fn a_binding_has_a_value_only_where_its_test_is_true() {
    assert_eq!(
        with_objects("if o is Int n && n > 0 {\n  Console.WriteLine(n)\n}"),
        OK
    );
    assert_eq!(
        with_objects("if !(o is Int n) {\n  return\n} else {\n  Console.WriteLine(n)\n}"),
        OK
    );
    assert_eq!(
        with_objects("while o is Int n && n > 0 {\n  Console.WriteLine(n)\n  return\n}"),
        OK
    );
    assert_eq!(with_objects("var ok = o is Int n && n > 0"), OK);
    assert_eq!(
        with_objects("if o is Int n {\n} else {\n  Console.WriteLine(n)\n}"),
        ["E0085"]
    );
    assert_eq!(
        with_objects("if !(o is Int n) {\n  Console.WriteLine(n)\n}"),
        ["E0085"]
    );
    assert_eq!(
        with_objects("if o is Int n || p is Int m {\n  Console.WriteLine(n)\n}"),
        ["E0085"]
    );
    assert_eq!(with_objects("var ok = o is Int n || n > 0"), ["E0085"]);
    // In a switch arm the binding always has its value.
    assert_eq!(
        with_objects("var d = o switch {\n  Int n when p is Int m && m > n => m,\n  Int n => n,\n  _ => 0\n}"),
        OK
    );
}

#[test]
fn e0085_names_the_test() {
    assert_eq!(
        rendered(&[(
            "main.bazz",
            "var o: Object = 1\nif o is Int n {\n} else {\n  Console.WriteLine(n)\n}\n"
        )]),
        "\
error[E0085]: `n` is read where `o is Int n` may be false
 --> main.bazz:4:21
  |
4 |   Console.WriteLine(n)
  |                     ^ `n` has a value only where the test is true
  |
  = help: use `n` where the test is true: in the block of `if o is Int n { ... }`, or after `&&` in the same condition
"
    );
}
