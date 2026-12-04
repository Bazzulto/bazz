//! The command lines of spec chapter 16's table, and of `bazz build`.

use super::{BuildLine, RunLine};

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

fn run(line: &str) -> Option<(bool, Vec<String>, Vec<String>)> {
    let words = words(line);
    let read = RunLine::read(&words)?;
    let owned = |list: Vec<&str>| list.into_iter().map(String::from).collect();
    Some((read.release, owned(read.program), owned(read.arguments)))
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|word| word.to_string()).collect()
}

/// Every row of the table in spec chapter 16, "How a program gets its
/// arguments", but the folder, which needs one on disk (below).
#[test]
fn run_reads_the_command_lines_of_the_spec() {
    let rows: [(&str, bool, &[&str], &[&str]); 5] = [
        ("greet.bazz Ana Bo", false, &["greet.bazz"], &["Ana", "Bo"]),
        ("--release greet.bazz Ana", true, &["greet.bazz"], &["Ana"]),
        (
            "main.bazz Shapes/Circle.bazz 3",
            false,
            &["main.bazz", "Shapes/Circle.bazz"],
            &["3"],
        ),
        (
            "lint.bazz -- other.bazz --strict",
            false,
            &["lint.bazz"],
            &["other.bazz", "--strict"],
        ),
        (
            "greet.bazz Ana --release",
            false,
            &["greet.bazz"],
            &["Ana", "--release"],
        ),
    ];
    for (line, release, program, arguments) in rows {
        assert_eq!(
            run(line),
            Some((release, strings(program), strings(arguments))),
            "bazz run {line}"
        );
    }
}

#[test]
fn run_takes_a_folder_or_a_bytecode_file_as_the_whole_program() {
    let folder = env!("CARGO_MANIFEST_DIR");
    let line = format!("{folder} 3 more.bazz");
    assert_eq!(
        run(&line),
        Some((
            false,
            vec![folder.to_string()],
            strings(&["3", "more.bazz"])
        ))
    );
    let words = words("app.bzc two.bazz --release");
    let read = RunLine::read(&words).expect("a program");
    assert!(read.is_bytecode());
    assert_eq!(read.program, ["app.bzc"]);
    assert_eq!(read.arguments, ["two.bazz", "--release"]);
}

#[test]
fn run_takes_a_project_or_a_solution_as_the_whole_program() {
    for (line, program, arguments) in [
        ("App.bazzproj Ana Bo", "App.bazzproj", &["Ana", "Bo"][..]),
        (
            "App.bazzproj notes.bazz 3",
            "App.bazzproj",
            &["notes.bazz", "3"],
        ),
        ("Shop.bazzsln -- --strict", "Shop.bazzsln", &["--strict"]),
        ("--release Shop.bazzsln x", "Shop.bazzsln", &["x"]),
    ] {
        let (_, found, passed) = run(line).expect("a program");
        assert_eq!(found, [program], "bazz run {line}");
        assert_eq!(passed, strings(arguments), "bazz run {line}");
    }
}

#[test]
fn run_without_a_program_takes_the_project_of_the_folder() {
    assert_eq!(run(""), Some((false, vec![], vec![])));
    assert_eq!(run("--release"), Some((true, vec![], vec![])));
}

#[test]
fn run_with_an_unknown_flag_is_a_usage_error() {
    assert_eq!(run("--fast greet.bazz"), None);
}

#[test]
fn build_takes_its_flags_anywhere_and_names_the_output() {
    let line_words = words("hello.bazz --release -o out/hi lib.bazz");
    let line = BuildLine::read(&line_words).expect("a program");
    assert!(line.release && !line.bytecode);
    assert_eq!(line.program, ["hello.bazz", "lib.bazz"]);
    assert_eq!(line.output_path().as_deref(), Some("out/hi"));

    let line_words = words("--bytecode tests/hello.bazz");
    let line = BuildLine::read(&line_words).expect("a program");
    assert_eq!(line.output_path().as_deref(), Some("hello.bzc"));

    let line_words = words("hello.bazz");
    let line = BuildLine::read(&line_words).expect("a program");
    let executable = format!("hello{}", std::env::consts::EXE_SUFFIX);
    assert_eq!(line.output_path(), Some(executable));
}

#[test]
fn build_without_a_program_or_an_output_name_is_a_usage_error() {
    for line in ["", "--release", "hello.bazz -o", "hello.bazz --fast"] {
        assert_eq!(BuildLine::read(&words(line)), None, "bazz build {line}");
    }
}

/// `bazz run -- list`: no program, so the project of this folder runs and
/// `list` is its argument, as `bazz help` promises.
#[test]
fn run_with_no_program_passes_the_words_after_the_dashes() {
    assert_eq!(run("--"), Some((false, vec![], vec![])));
    assert_eq!(
        run("-- list --all"),
        Some((false, vec![], vec!["list".into(), "--all".into()]))
    );
    assert_eq!(
        run("--release -- list"),
        Some((true, vec![], vec!["list".into()]))
    );
}
