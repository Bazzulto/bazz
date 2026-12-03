//! `Bazzulto.CommandLine` (spec chapter 27) from Bazz: the getters, the
//! errors of defining and asking, and how `ParseOrExit` ends the program.
//! The reading rules and messages have their own tests in `cmdline/tests.rs`.

use super::*;

fn program(body: &str) -> String {
    format!(
        "import Bazzulto.CommandLine\nvar tool = new Command(\"tool\", \"Does things.\")\n{body}"
    )
}

fn ending(body: &str) -> (String, u8) {
    let mut result = checked(&[(MAIN, &program(body))]);
    let mut out = Vec::new();
    let (outcome, _) = run_keeping_heap(
        &mut result.program,
        &result.files,
        &mut out,
        Options::default(),
        Heap::new(),
        Vec::new(),
    );
    let code = outcome.expect("the program ends without a failure");
    (String::from_utf8(out).expect("UTF-8 output"), code)
}

fn thrown(statement: &str) -> String {
    run(&program(&format!(
        "tool.AddFlag(\"all\", \"a\", \"\").AddOption(\"n\", null, \"\", null).AddPositional(\"p\", \"\", false).AddVariadic(\"rest\", \"\")\ntry {{\n  {statement}\n}} catch (e: Error) {{\n  Console.WriteLine(\"{{typeof(e).Name}}: {{e.Message}}\")\n}}\n"
    )))
    .trim_end()
    .to_string()
}

#[test]
fn the_getters_give_what_was_read_and_the_defaults() {
    let out = run(&program(
        r#"
tool.AddFlag("verbose", "v", "").AddOption("count", "c", "", "4").AddOption("ratio", null, "", null)
tool.AddRepeatableOption("tag", "t", "").AddPositional("file", "", true).AddVariadic("more", "")
var r = tool.Parse(["-v", "-t", "a", "x", "--tag", "b", "y", "z", "--ratio=0.5"])
Console.WriteLine(r.HasError)
Console.WriteLine(r.GetFlag("verbose"))
Console.WriteLine(r.GetValue("count"))
Console.WriteLine(r.GetInt("count"))
Console.WriteLine(r.GetFloat("ratio"))
Console.WriteLine(r.GetValues("tag"))
Console.WriteLine(r.GetPositional("file"))
Console.WriteLine(r.GetValues("more"))
Console.WriteLine(r.Positionals)
"#,
    ));
    assert_eq!(
        out,
        "false\ntrue\n4\n4\n0.5\n[\"a\", \"b\"]\nx\n[\"y\", \"z\"]\n[\"x\", \"y\", \"z\"]\n"
    );
}

#[test]
fn every_error_of_defining_and_asking_is_an_argument_error() {
    let cases = [
        ("tool.AddFlag(\"Bad\", null, \"\")", "ArgumentError: \"Bad\" is not a valid name: use lowercase letters, digits and -, starting with a letter"),
        ("tool.AddFlag(\"all\", null, \"\")", "ArgumentError: the name \"all\" is already used"),
        ("tool.AddFlag(\"help\", null, \"\")", "ArgumentError: the name \"help\" is reserved"),
        ("tool.AddFlag(\"x\", \"a\", \"\")", "ArgumentError: the short name \"a\" is already used"),
        ("tool.AddFlag(\"x\", \"hh\", \"\")", "ArgumentError: \"hh\" is not a valid short name: use one letter"),
        ("tool.AddPositional(\"q\", \"\", false)", "ArgumentError: the positional \"q\" cannot follow the variadic positional \"rest\""),
        ("tool.Parse([]).GetFlag(\"zz\")", "ArgumentError: \"zz\" is not defined in this command"),
        ("tool.Parse([]).GetFlag(\"n\")", "ArgumentError: \"n\" is not a flag"),
        ("tool.Parse([]).GetValue(\"all\")", "ArgumentError: \"all\" is not an option"),
        ("tool.Parse([]).GetPositional(\"n\")", "ArgumentError: \"n\" is not a positional"),
        ("tool.Parse([]).GetValues(\"n\")", "ArgumentError: \"n\" does not take several values"),
        ("tool.Parse([]).GetInt(\"rest\")", "ArgumentError: \"rest\" does not hold a single value"),
        ("tool.Parse([\"--n\", \"x\"]).GetInt(\"n\")", "FormatError: \"x\" is not an Int"),
        ("tool.Parse([\"--n\", \"x\"]).GetFloat(\"n\")", "FormatError: \"x\" is not a Float"),
        ("tool.Parse([\"--n\", \"x\"]).GetBool(\"n\")", "FormatError: \"x\" is not a Bool"),
        ("tool.Help(10)", "ArgumentError: the width 10 is below 40"),
    ];
    for (statement, expected) in cases {
        assert_eq!(thrown(statement), expected, "{statement}");
    }
}

#[test]
fn parse_or_exit_answers_help_the_version_and_mistakes() {
    let (out, code) = ending(
        "tool.Version = \"1.2\"\ntool.ParseOrExit([\"-h\"])\nConsole.WriteLine(\"not here\")\n",
    );
    assert_eq!(code, 0);
    assert!(
        out.starts_with("Does things.\n\nUsage: tool [options]\n"),
        "{out}"
    );
    let (out, code) = ending("tool.Version = \"1.2\"\ntool.ParseOrExit([\"--version\"])\n");
    assert_eq!((out.as_str(), code), ("tool 1.2\n", 0));
    let (out, code) = ending("tool.ParseOrExit([\"--nope\"])\nConsole.WriteLine(\"not here\")\n");
    assert_eq!((out.as_str(), code), ("", 2));
    let (out, code) = ending("var r = tool.ParseOrExit([])\nConsole.WriteLine(r.HasError)\n");
    assert_eq!((out.as_str(), code), ("false\n", 0));
}
