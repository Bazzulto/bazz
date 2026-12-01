//! Nullable types and flow narrowing (spec chapter 3, "null and nullable
//! types").

use crate::tests::{rendered, script_codes};

const OK: [&str; 0] = [];

#[test]
fn null_fits_only_a_nullable_type_e0030() {
    assert_eq!(script_codes("var nick: String? = null\n"), OK);
    assert_eq!(
        rendered(&[("main.bazz", "var name: String = null\n")]),
        "\
error[E0030]: `null` cannot be stored in a `String`
 --> main.bazz:1:20
  |
1 | var name: String = null
  |                    ^^^^ `name` is a String, which is never null
  |
  = help: if it may be empty, declare it nullable: `var name: String? = null`
"
    );
    // A value that is never null is simply never equal to `null`.
    assert_eq!(
        script_codes("var n = 1\nvar b = n == null\n"),
        Vec::<&str>::new()
    );
}

#[test]
fn a_member_of_a_nullable_value_needs_a_check_e0031() {
    assert_eq!(
        script_codes("var nick: String? = null\nConsole.WriteLine(nick.Length)\n"),
        ["E0031"]
    );
    assert_eq!(
        script_codes(
            "var nick: String? = null\nif nick != null {\n  Console.WriteLine(nick.Length)\n}\n"
        ),
        OK
    );
    assert_eq!(
        script_codes("var n: Int? = null\nvar m = n + 1\n"),
        ["E0031"]
    );
    assert_eq!(
        script_codes("var xs: List<Int>? = null\nvar x = xs[0]\n"),
        ["E0031"]
    );
}

#[test]
fn a_t_fits_a_t_nullable_and_not_the_other_way() {
    assert_eq!(script_codes("var s = \"a\"\nvar t: String? = s\n"), OK);
    assert_eq!(
        script_codes("var s: String? = null\nvar t: String = s\n"),
        ["E0043"]
    );
}

#[test]
fn an_early_exit_narrows_the_rest_of_the_block() {
    let greet = "function Greet(nick: String?) String {\n  if nick == null {\n    return \"hello\"\n  }\n  return \"hello, {nick.Upper()}\"\n}\n";
    assert_eq!(script_codes(greet), OK);
    let throws =
        "function F(s: String?) Int throws {\n  if s == null { throw new Error(\"no\") }\n  return s.Length\n}\n";
    assert_eq!(script_codes(throws), OK);
    let in_loop = "function F(xs: List<String?>) {\n  for x in xs {\n    if x == null { continue }\n    Console.WriteLine(x.Length)\n  }\n}\n";
    assert_eq!(script_codes(in_loop), OK);
}

#[test]
fn and_or_and_not_combine_what_they_check() {
    let source = "function F(n: String?) Int {\n  if n != null && n.Length > 2 { return n.Length }\n  if n == null || n.Length == 0 { return 0 }\n  return n.Length\n}\n";
    assert_eq!(script_codes(source), OK);
    assert_eq!(
        script_codes(
            "function F(n: String?) Int {\n  if !(n == null) { return n.Length }\n  return 0\n}\n"
        ),
        OK
    );
}

#[test]
fn an_assignment_changes_what_is_known() {
    let fixed =
        "function F(s: String?) Int {\n  if s == null { s = \"a\" }\n  return s.Length\n}\n";
    assert_eq!(script_codes(fixed), OK);
    let reset = "function F(s: String?) Int {\n  if s != null {\n    s = null\n    return s.Length\n  }\n  return 0\n}\n";
    assert_eq!(script_codes(reset), ["E0031"]);
}

#[test]
fn a_check_says_nothing_inside_a_lambda_or_for_a_field() {
    let lambda = "function F(y: String?) {\n  if y != null {\n    var g = () => y.Length\n  }\n}\n";
    assert_eq!(script_codes(lambda), ["E0031"]);
    let field = "class C {\n  name: String?\n  function F() Int {\n    if name != null { return name.Length }\n    return 0\n  }\n}\n";
    assert_eq!(script_codes(field), ["E0031"]);
    let changed_by_lambda = "function F(s: String?) Int {\n  var clear = () => { s = null }\n  if s != null { return s.Length }\n  return 0\n}\n";
    assert_eq!(script_codes(changed_by_lambda), ["E0031"]);
}

#[test]
fn inside_a_lambda_only_its_own_variables_narrow() {
    let outer = "var nick: String? = null\nvar f = () => {\n  if nick != null {\n    Console.WriteLine(nick.Length)\n  }\n}\n";
    assert_eq!(script_codes(outer), ["E0031"]);
    let copied = "var nick: String? = null\nvar f = () => {\n  var local = nick\n  if local != null {\n    Console.WriteLine(local.Length)\n  }\n}\n";
    assert_eq!(script_codes(copied), Vec::<&str>::new());
    let parameter =
        "var f = (s: String?) => {\n  if s != null {\n    Console.WriteLine(s.Length)\n  }\n}\n";
    assert_eq!(script_codes(parameter), Vec::<&str>::new());
}
