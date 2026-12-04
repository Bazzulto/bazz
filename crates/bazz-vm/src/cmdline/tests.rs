//! Tests of the rules and messages of spec chapter 27.

use super::*;

fn tool() -> Spec {
    let mut spec = Spec {
        name: "tool".into(),
        description: "Counts things in files.".into(),
        version: Some("1.2".into()),
        ..Spec::default()
    };
    spec.add_flag("verbose", Some("v"), "Say more").unwrap();
    spec.add_flag("all", Some("a"), "").unwrap();
    spec.add_option("count", Some("c"), "How many", Some("1".into()), false)
        .unwrap();
    spec.add_option("tag", Some("t"), "A tag", None, true)
        .unwrap();
    spec.add_positional("input", "The file to read", true)
        .unwrap();
    spec.add_positional("output", "Where to write", false)
        .unwrap();
    spec
}

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

fn error(words: &[&str]) -> String {
    tool().parse(&args(words)).error.expect("an error")
}

#[test]
fn options_and_flags_in_all_their_forms() {
    let found = tool().parse(&args(&[
        "-va",
        "--count=3",
        "-t",
        "x",
        "--tag",
        "y",
        "-tz",
        "in",
    ]));
    assert_eq!(found.error, None);
    assert!(found.flag("verbose") && found.flag("all"));
    assert_eq!(found.values("count"), ["3"]);
    assert_eq!(found.values("tag"), ["x", "y", "z"]);
    assert_eq!(found.values("input"), ["in"]);
}

#[test]
fn an_option_takes_the_next_argument_whatever_it_looks_like() {
    let found = tool().parse(&args(&["--count", "-1", "in"]));
    assert_eq!(found.values("count"), ["-1"]);
}

#[test]
fn negative_numbers_and_a_lone_dash_are_positionals() {
    let found = tool().parse(&args(&["-5", "-"]));
    assert_eq!(found.positionals, ["-5", "-"]);
    assert_eq!(found.values("output"), ["-"]);
}

#[test]
fn double_dash_ends_the_options() {
    let found = tool().parse(&args(&["--", "--verbose", "-x", "y"]));
    assert!(!found.flag("verbose"));
    assert_eq!(found.error, Some("unexpected argument \"y\"".into()));
    assert_eq!(found.values("input"), ["--verbose"]);
}

#[test]
fn help_and_version_stop_the_reading() {
    let found = tool().parse(&args(&["--bogus", "x"]));
    assert!(found.error.is_some());
    let found = tool().parse(&args(&["-v", "--help", "--bogus"]));
    assert!(found.help && found.error.is_none());
    let found = tool().parse(&args(&["-vh"]));
    assert!(found.help);
    let found = tool().parse(&args(&["--version"]));
    assert!(found.version && found.error.is_none());
}

#[test]
fn every_message_of_reading() {
    assert_eq!(error(&["--nope"]), "unknown option --nope");
    assert_eq!(error(&["-x"]), "unknown option -x");
    assert_eq!(error(&["-vx"]), "unknown option -x");
    assert_eq!(error(&["--count"]), "--count needs a value");
    assert_eq!(error(&["-c"]), "--count needs a value");
    assert_eq!(error(&["--verbose=1"]), "--verbose takes no value");
    assert_eq!(error(&["--count", "1", "-c2"]), "--count was given twice");
    assert_eq!(error(&[]), "missing the required argument <input>");
    assert_eq!(error(&["a", "b", "c"]), "unexpected argument \"c\"");
}

#[test]
fn a_variadic_positional_takes_the_rest() {
    let mut spec = Spec::default();
    spec.add_positional("mode", "", true).unwrap();
    spec.add_variadic("files", "").unwrap();
    let found = spec.parse(&args(&["m", "a", "b"]));
    assert_eq!(found.values("files"), ["a", "b"]);
    assert_eq!(spec.parse(&args(&["m"])).values("files").len(), 0);
}

#[test]
fn every_message_of_defining() {
    let mut spec = tool();
    let mut flag = |name: &str, short: Option<&str>| spec.add_flag(name, short, "").unwrap_err();
    assert_eq!(
        flag("Bad", None),
        "\"Bad\" is not a valid name: use lowercase letters, digits and -, starting with a letter"
    );
    assert_eq!(flag("help", None), "the name \"help\" is reserved");
    assert_eq!(flag("version", None), "the name \"version\" is reserved");
    assert_eq!(flag("count", None), "the name \"count\" is already used");
    assert_eq!(
        flag("new", Some("ab")),
        "\"ab\" is not a valid short name: use one letter"
    );
    assert_eq!(
        flag("new", Some("1")),
        "\"1\" is not a valid short name: use one letter"
    );
    assert_eq!(flag("new", Some("h")), "the short name \"h\" is reserved");
    assert_eq!(
        flag("new", Some("v")),
        "the short name \"v\" is already used"
    );
    assert_eq!(
        spec.add_positional("last", "", true).unwrap_err(),
        "the required positional \"last\" cannot follow an optional one"
    );
    spec.add_variadic("rest", "").unwrap();
    assert_eq!(
        spec.add_positional("more", "", false).unwrap_err(),
        "the positional \"more\" cannot follow the variadic positional \"rest\""
    );
}

#[test]
fn getters_check_the_kind_of_the_name() {
    let spec = tool();
    assert!(spec.check_getter("verbose", Ask::Flag).is_ok());
    assert_eq!(
        spec.check_getter("zzz", Ask::Flag).unwrap_err(),
        "\"zzz\" is not defined in this command"
    );
    assert_eq!(
        spec.check_getter("count", Ask::Flag).unwrap_err(),
        "\"count\" is not a flag"
    );
    assert_eq!(
        spec.check_getter("verbose", Ask::Option).unwrap_err(),
        "\"verbose\" is not an option"
    );
    assert_eq!(
        spec.check_getter("count", Ask::Positional).unwrap_err(),
        "\"count\" is not a positional"
    );
    assert_eq!(
        spec.check_getter("count", Ask::Several).unwrap_err(),
        "\"count\" does not take several values"
    );
    assert_eq!(
        spec.check_getter("tag", Ask::Single).unwrap_err(),
        "\"tag\" does not hold a single value"
    );
    assert_eq!(spec.default_of("count"), Some("1"));
}

#[test]
fn the_help_text_has_the_exact_layout() {
    let expected = "\
Counts things in files.

Usage: tool [options] <input> [output]

Arguments:
  <input>              The file to read
  <output>             Where to write

Options:
  -v, --verbose        Say more
  -a, --all
  -c, --count <value>  How many (default: 1)
  -t, --tag <value>    A tag
  -h, --help           Show this help
      --version        Show the version
";
    assert_eq!(tool().help(80), expected);
}

#[test]
fn long_descriptions_wrap_under_their_column() {
    let mut spec = Spec {
        name: "t".into(),
        ..Spec::default()
    };
    spec.add_flag(
        "go",
        None,
        "one two three four five six seven eight nine ten eleven twelve",
    )
    .unwrap();
    let help = spec.help(40);
    let lines: Vec<&str> = help.lines().collect();
    assert!(
        lines.iter().all(|line| line.chars().count() <= 40),
        "{help}"
    );
    let go = lines
        .iter()
        .position(|line| line.starts_with("      --go"))
        .unwrap();
    assert!(lines[go + 1].starts_with(&" ".repeat(2 + 10 + 2)), "{help}");
}
