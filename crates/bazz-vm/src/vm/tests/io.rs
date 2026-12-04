//! The files and the environment (spec chapter 16): every message of the
//! error table, the rules of the listings, the paths, and how a program
//! ends.

use std::fs;
use std::path::PathBuf;

use super::*;

/// A new empty folder for one test, named after it.
fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("bazz-io-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

/// Runs a program that starts with `import Bazzulto.IO`, and gives what
/// it printed.
fn io(body: &str) -> String {
    run(&format!("import Bazzulto.IO\n{body}"))
}

/// What a program prints, and the exit code it ends with.
fn ending(source: &str, arguments: &[&str]) -> (String, u8) {
    let mut result = checked(&[(MAIN, source)]);
    let mut out = Vec::new();
    let arguments = arguments.iter().map(|word| word.to_string()).collect();
    let (outcome, _) = run_keeping_heap(
        &mut result.program,
        &result.files,
        &mut out,
        Options::default(),
        Heap::new(),
        arguments,
    );
    let code = outcome.expect("the program ends without a failure");
    (String::from_utf8(out).expect("UTF-8 output"), code)
}

/// The class and message a statement throws, caught and printed.
fn thrown(statement: &str) -> String {
    io(&format!(
        "try {{\n  {statement}\n}} catch (e: Error) {{\n  Console.WriteLine(\"{{typeof(e).Name}}: {{e.Message}}\")\n}}\n"
    ))
    .trim_end()
    .to_string()
}

#[test]
fn a_file_makes_the_round_trip_of_text_lines_and_bytes() {
    let folder = scratch("round");
    let base = folder.display();
    let out = io(&format!(
        r#"
var file = Path.Combine("{base}", "a.txt")
var e1 = try File.WriteAllText(file, "one{{Char.FromCode(13)}}\ntwo\n\nlast")
Console.WriteLine((try File.ReadAllLines(file)).OrElse([]))
var e2 = try File.AppendAllText(file, "!")
Console.WriteLine((try File.ReadAllText(file)).OrElse("").Length)
var e3 = try File.WriteAllLines(file, ["a", "b"])
Console.WriteLine((try File.ReadAllText(file)).OrElse("") == "a\nb\n")
var e4 = try File.WriteAllBytes(file, [1.ToByte(), 255.ToByte()])
Console.WriteLine((try File.ReadAllBytes(file)).OrElse([]))
var e5 = try File.WriteAllText(file, "")
Console.WriteLine((try File.ReadAllLines(file)).OrElse(["?"]))
Console.WriteLine(File.Exists(file))
Console.WriteLine(Directory.Exists(file))
"#
    ));
    assert_eq!(
        out,
        "[\"one\", \"two\", \"\", \"last\"]\n15\ntrue\n[1, 255]\n[]\ntrue\nfalse\n"
    );
}

#[test]
fn a_byte_order_mark_is_skipped_and_bytes_that_are_not_utf8_are_a_format_error() {
    let folder = scratch("bom");
    fs::write(folder.join("bom.txt"), b"\xEF\xBB\xBFhi\r\n").unwrap();
    fs::write(folder.join("bad.txt"), b"\xFF\xFE").unwrap();
    let base = folder.display();
    let out = io(&format!(
        r#"
Console.WriteLine((try File.ReadAllText("{base}/bom.txt")).OrElse("?").Length)
Console.WriteLine((try File.ReadAllLines("{base}/bom.txt")).OrElse([]))
"#
    ));
    assert_eq!(out, "4\n[\"hi\"]\n");
    let out = thrown(&format!("File.ReadAllText(\"{base}/bad.txt\")"));
    assert_eq!(
        out,
        format!("FormatError: \"{base}/bad.txt\" is not UTF-8 text")
    );
    let out = thrown(&format!("File.ReadAllLines(\"{base}/bad.txt\")"));
    assert_eq!(
        out,
        format!("FormatError: \"{base}/bad.txt\" is not UTF-8 text")
    );
}

#[test]
fn a_missing_path_is_a_not_found_error_naming_it() {
    let folder = scratch("missing");
    let base = folder.display();
    for statement in [
        "File.ReadAllText(\"{}/no\")",
        "File.ReadAllBytes(\"{}/no\")",
        "File.Delete(\"{}/no\")",
        "File.Move(\"{}/no\", \"{}/other\")",
        "File.Copy(\"{}/no\", \"{}/other\")",
        "File.WriteAllText(\"{}/no/deeper.txt\", \"x\")",
        "Directory.GetFiles(\"{}/no\")",
        "Directory.Delete(\"{}/no\")",
        "Directory.Delete(\"{}/no\", true)",
        "Directory.SetCurrentDirectory(\"{}/no\")",
    ] {
        let statement = statement.replace("{}", &base.to_string());
        let shown = if statement.contains("deeper") {
            format!("{base}/no/deeper.txt")
        } else {
            format!("{base}/no")
        };
        let out = thrown(&statement);
        assert_eq!(
            out,
            format!("NotFoundError: \"{shown}\" does not exist"),
            "{statement}"
        );
    }
}

#[test]
fn a_move_or_copy_names_the_path_the_failure_is_about() {
    let folder = scratch("two");
    let base = folder.display();
    fs::write(folder.join("a"), "a").unwrap();
    fs::write(folder.join("b"), "b").unwrap();
    fs::create_dir(folder.join("d")).unwrap();
    for (statement, message) in [
        (
            format!("File.Copy(\"{base}/a\", \"{base}/b\")"),
            format!("IOError: \"{base}/b\" already exists"),
        ),
        (
            format!("File.Move(\"{base}/a\", \"{base}/b\")"),
            format!("IOError: \"{base}/b\" already exists"),
        ),
        (
            format!("File.Copy(\"{base}/a\", \"{base}/d\")"),
            format!("IOError: \"{base}/d\" is a directory"),
        ),
        (
            format!("File.Copy(\"{base}/d\", \"{base}/new\")"),
            format!("IOError: \"{base}/d\" is a directory"),
        ),
        (
            format!("Directory.Move(\"{base}/a\", \"{base}/new\")"),
            format!("IOError: \"{base}/a\" is not a directory"),
        ),
        (
            format!("Directory.Move(\"{base}/d\", \"{base}/a\")"),
            format!("IOError: \"{base}/a\" already exists"),
        ),
        (
            format!("File.Copy(\"{base}/a\", \"{base}/no/c\")"),
            format!("NotFoundError: \"{base}/no/c\" does not exist"),
        ),
    ] {
        assert_eq!(thrown(&statement), message, "{statement}");
    }
    let out = io(&format!(
        "var e = try File.Copy(\"{base}/a\", \"{base}/b\", true)\nConsole.WriteLine(e)\nConsole.WriteLine((try File.ReadAllText(\"{base}/b\")).OrElse(\"\"))"
    ));
    assert_eq!(out, "null\na\n");
}

#[test]
fn the_other_failures_have_the_messages_of_the_table() {
    let folder = scratch("others");
    let base = folder.display();
    fs::write(folder.join("file"), "x").unwrap();
    fs::create_dir(folder.join("full")).unwrap();
    fs::write(folder.join("full").join("x"), "x").unwrap();
    let long = "n".repeat(300);
    for (statement, message) in [
        (
            format!("File.ReadAllText(\"{base}\")"),
            format!("IOError: \"{base}\" is a directory"),
        ),
        (
            format!("File.WriteAllText(\"{base}\", \"x\")"),
            format!("IOError: \"{base}\" is a directory"),
        ),
        (
            format!("File.Delete(\"{base}/full\")"),
            format!("IOError: \"{base}/full\" is a directory"),
        ),
        (
            format!("Directory.GetFiles(\"{base}/file\")"),
            format!("IOError: \"{base}/file\" is not a directory"),
        ),
        (
            format!("File.ReadAllText(\"{base}/file/inside\")"),
            format!("IOError: \"{base}/file/inside\" is not a directory"),
        ),
        (
            format!("Directory.CreateDirectory(\"{base}/file\")"),
            format!("IOError: \"{base}/file\" already exists"),
        ),
        (
            format!("Directory.Delete(\"{base}/full\")"),
            format!("IOError: \"{base}/full\" is not empty"),
        ),
        (
            format!("File.ReadAllText(\"{base}/{long}\")"),
            format!("IOError: the name \"{base}/{long}\" is too long"),
        ),
    ] {
        assert_eq!(thrown(&statement), message, "{statement}");
    }
}

#[cfg(unix)]
#[test]
fn a_missing_permission_is_access_denied() {
    use std::os::unix::fs::PermissionsExt;
    let folder = scratch("denied");
    let file = folder.join("secret");
    fs::write(&file, "x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    // A program running as the superuser may read it anyway.
    if fs::read(&file).is_ok() {
        return;
    }
    let out = thrown(&format!("File.ReadAllText(\"{}\")", file.display()));
    assert_eq!(
        out,
        format!("IOError: access to \"{}\" is denied", file.display())
    );
}

#[cfg(unix)]
#[test]
fn links_are_followed_except_by_delete_and_move() {
    use std::os::unix::fs::symlink;
    let folder = scratch("links");
    let base = folder.display();
    fs::write(folder.join("target"), "t").unwrap();
    fs::create_dir(folder.join("dir")).unwrap();
    fs::write(folder.join("dir").join("inner"), "i").unwrap();
    symlink(folder.join("target"), folder.join("flink")).unwrap();
    symlink(folder.join("dir"), folder.join("dlink")).unwrap();
    symlink(folder.join("nothing"), folder.join("dangling")).unwrap();
    let out = io(&format!(
        r#"
Console.WriteLine(File.Exists("{base}/flink"))
Console.WriteLine(Directory.Exists("{base}/dlink"))
Console.WriteLine((try File.ReadAllText("{base}/flink")).OrElse("?"))
Console.WriteLine((try Directory.GetFiles("{base}")).OrElse([]).Map(p => Path.GetFileName(p)))
Console.WriteLine((try Directory.GetDirectories("{base}")).OrElse([]).Map(p => Path.GetFileName(p)))
var e1 = try File.Delete("{base}/flink")
Console.WriteLine(File.Exists("{base}/target"))
var e2 = try Directory.Delete("{base}/dir", true)
"#
    ));
    assert_eq!(
        out,
        "true\ntrue\nt\n[\"dangling\", \"flink\", \"target\"]\n[\"dir\", \"dlink\"]\ntrue\n"
    );
    // Deleting a directory with a link inside never reaches the link's target.
    let outside = scratch("links-outside");
    fs::write(outside.join("keep"), "k").unwrap();
    symlink(&outside, folder.join("dlink2")).unwrap();
    let out = io(&format!(
        "var e = try Directory.Delete(\"{base}\", true)\nConsole.WriteLine(Directory.Exists(\"{base}\"))"
    ));
    assert_eq!(out, "false\n");
    assert!(outside.join("keep").exists());
    let moved = scratch("links-move");
    symlink(folder.join("gone"), moved.join("l")).unwrap();
    let out = io(&format!(
        "var e = try File.Move(\"{0}/l\", \"{0}/m\")\nConsole.WriteLine(e)",
        moved.display()
    ));
    assert_eq!(out, "null\n");
    assert!(fs::symlink_metadata(moved.join("m")).is_ok());
}

#[test]
fn listings_are_sorted_by_the_codes_of_the_characters() {
    let folder = scratch("sorted");
    for name in ["a.txt", "B.txt", "c.txt", "Z"] {
        fs::write(folder.join(name), "").unwrap();
    }
    fs::create_dir(folder.join("sub")).unwrap();
    let base = folder.display();
    let out = io(&format!(
        r#"
for p in (try Directory.GetFiles("{base}")).OrElse([]) {{ Console.WriteLine(Path.GetFileName(p)) }}
Console.WriteLine(Path.GetDirectoryName((try Directory.GetDirectories("{base}")).OrElse([""])[0]) == "{base}")
"#
    ));
    assert_eq!(out, "B.txt\nZ\na.txt\nc.txt\ntrue\n");
}

#[test]
fn directories_are_created_with_what_is_on_their_way_and_moved_and_deleted() {
    let folder = scratch("dirs");
    let base = folder.display();
    let out = io(&format!(
        r#"
var e1 = try Directory.CreateDirectory("{base}/a/b/c")
var e2 = try Directory.CreateDirectory("{base}/a/b/c")
Console.WriteLine(Directory.Exists("{base}/a/b/c"))
var e3 = try Directory.Move("{base}/a", "{base}/z")
Console.WriteLine(Directory.Exists("{base}/z/b"))
var e4 = try Directory.Delete("{base}/z/b/c")
Console.WriteLine(Directory.Exists("{base}/z/b/c"))
"#
    ));
    assert_eq!(out, "true\ntrue\nfalse\n");
}

#[test]
fn the_current_directory_is_read_and_set() {
    let folder = scratch("cwd");
    let base = folder.canonicalize().unwrap();
    let out = io(&format!(
        r#"
var e = try Directory.SetCurrentDirectory("{0}")
Console.WriteLine((try Directory.GetCurrentDirectory()).OrElse("") == "{0}")
Console.WriteLine((try Path.GetFullPath("x/./y//z")).OrElse("") == "{0}/x/y/z")
"#,
        base.display()
    ));
    assert_eq!(out, "true\ntrue\n");
}

#[test]
fn paths_are_worked_on_as_text() {
    let out = io(r#"
Console.WriteLine(Path.Combine("docs", "guide.md"))
Console.WriteLine(Path.Combine("a/", "b"))
Console.WriteLine(Path.Combine("a", "/b", "c"))
Console.WriteLine(Path.Combine("a", "", "c"))
Console.WriteLine(Path.Combine("", ""))
Console.WriteLine(Path.GetFileName("docs/guide.md"))
Console.WriteLine(Path.GetFileName("docs/"))
Console.WriteLine(Path.GetExtension("docs/guide.md"))
Console.WriteLine(Path.GetExtension("a.tar.gz"))
Console.WriteLine(Path.GetExtension(".profile"))
Console.WriteLine(Path.GetExtension("name."))
Console.WriteLine(Path.GetExtension("noext"))
Console.WriteLine(Path.GetFileNameWithoutExtension("docs/guide.md"))
Console.WriteLine(Path.GetFileNameWithoutExtension(".profile"))
Console.WriteLine(Path.ChangeExtension("a.txt", "md"))
Console.WriteLine(Path.ChangeExtension("a.txt", ".md"))
Console.WriteLine(Path.ChangeExtension("a.txt", null))
Console.WriteLine(Path.ChangeExtension("a", "md"))
Console.WriteLine(Path.ChangeExtension("dir.d/a", "md"))
Console.WriteLine(Path.GetDirectoryName("docs/guide.md"))
Console.WriteLine(Path.GetDirectoryName("/notes"))
Console.WriteLine(Path.GetDirectoryName("notes") == "")
Console.WriteLine(Path.GetDirectoryName("/"))
Console.WriteLine(Path.IsPathRooted("/a"))
Console.WriteLine(Path.IsPathRooted("a"))
Console.WriteLine((try Path.GetFullPath("/a//./b/../c/")).OrElse(""))
"#);
    assert_eq!(
        out,
        "docs/guide.md\na/b\n/b/c\na/c\n\nguide.md\n\n.md\n.gz\n\n\n\nguide\n.profile\na.md\na.md\na\na.md\ndir.d/a.md\ndocs\n/\ntrue\nnull\ntrue\nfalse\n/a/b/../c\n"
    );
}

#[test]
fn environment_variables_are_read_set_and_removed() {
    let out = run(r#"
Console.WriteLine(Environment.GetVariable("BAZZ_TEST_UNSET"))
Environment.SetVariable("BAZZ_TEST_VAR", "one")
Console.WriteLine(Environment.GetVariable("BAZZ_TEST_VAR"))
Environment.SetVariable("BAZZ_TEST_VAR", null)
Console.WriteLine(Environment.GetVariable("BAZZ_TEST_VAR"))
Console.WriteLine(Environment.GetVariable("bazz_test_var"))
"#);
    assert_eq!(out, "null\none\nnull\nnull\n");
}

#[test]
fn a_variable_the_system_cannot_store_is_an_argument_error() {
    let caught = |statement: &str| {
        run(&format!(
            "try {{\n  {statement}\n}} catch (e: ArgumentError) {{\n  Console.WriteLine(e.Message)\n}}\n"
        ))
        .trim_end()
        .to_string()
    };
    assert_eq!(
        caught("Environment.SetVariable(\"\", \"x\")"),
        "\"\" cannot name an environment variable"
    );
    assert_eq!(
        caught("Environment.SetVariable(\"A=B\", \"x\")"),
        "\"A=B\" cannot name an environment variable"
    );
    assert_eq!(
        caught("Environment.SetVariable(\"A{Char.FromCode(0)}B\", \"x\")"),
        "\"A\0B\" cannot name an environment variable"
    );
    assert_eq!(
        caught("Environment.SetVariable(\"A\", \"x{Char.FromCode(0)}y\")"),
        "the value of \"A\" holds the character with the code 0"
    );
}

#[test]
fn the_arguments_come_without_the_program_name() {
    let (out, code) = ending(
        "Console.WriteLine(Environment.Args)\nEnvironment.Args.Add(\"x\")\nConsole.WriteLine(Environment.Args.Length)",
        &["Ana", "Bo"],
    );
    assert_eq!((out.as_str(), code), ("[\"Ana\", \"Bo\"]\n2\n", 0));
}

#[test]
fn the_exit_code_is_kept_until_the_script_ends() {
    let (out, code) = ending(
        "Console.WriteLine(Environment.ExitCode)\nEnvironment.ExitCode = 7\ntry {\n  Console.WriteLine(Environment.ExitCode)\n} finally {\n  Console.WriteLine(\"cleanup\")\n}",
        &[],
    );
    assert_eq!((out.as_str(), code), ("0\n7\ncleanup\n", 7));
}

#[test]
fn exit_ends_the_program_at_once_without_finally_defer_or_catch() {
    let (out, code) = ending(
        "function Stop() {\n  defer Console.WriteLine(\"deferred\")\n  Environment.Exit(3)\n}\ntry {\n  Console.Write(\"before \")\n  Stop()\n} catch (e: Error) {\n  Console.WriteLine(\"caught\")\n} finally {\n  Console.WriteLine(\"finally\")\n}\nConsole.WriteLine(\"after\")",
        &[],
    );
    assert_eq!((out.as_str(), code), ("before ", 3));
}

#[test]
fn an_exit_code_outside_0_to_255_is_an_argument_error() {
    for statement in ["Environment.Exit(256)", "Environment.ExitCode = -1"] {
        let out = run(&format!(
            "try {{\n  {statement}\n}} catch (e: ArgumentError) {{\n  Console.WriteLine(e.Message)\n}}\n"
        ));
        let code = if statement.contains("256") { 256 } else { -1 };
        assert_eq!(out, format!("the exit code {code} is outside 0 to 255\n"));
    }
    let (_, code) = ending("Environment.Exit(255)", &[]);
    assert_eq!(code, 255);
}

#[test]
fn an_io_error_is_an_error_of_its_own_class() {
    let out = io(r#"
try {
  throw new IOError("disk gone")
} catch (e: IOError) {
  Console.WriteLine(e.Message)
}
"#);
    assert_eq!(out, "disk gone\n");
    let (class, message, _, _) = exception_of("import Bazzulto.IO\nthrow new IOError(\"x\")");
    assert_eq!((class.as_str(), message.as_str()), ("IOError", "x"));
}

#[test]
fn the_variables_come_as_a_sorted_dictionary_and_a_file_has_a_time() {
    let folder = scratch("times");
    fs::write(folder.join("t.txt"), "x").unwrap();
    let out = io(&format!(
        r#"
Environment.SetVariable("BAZZ_TEST_B", "2")
Environment.SetVariable("BAZZ_TEST_A", "1")
var all = Environment.GetVariables()
var names = all.Keys
Console.WriteLine(all["BAZZ_TEST_A"] + all["BAZZ_TEST_B"])
var first = ""
for name in names {{
  if first == "" && name.Contains("BAZZ_TEST_") {{ first = name }}
}}
Console.WriteLine(first)
var when = (try File.GetLastWriteTimeUtc("{folder}/t.txt")).OrThrow("no time")
Console.WriteLine(when.Year >= 2026)
var gone, err = try File.GetLastWriteTimeUtc("{folder}/none.txt")
if err != null {{ Console.WriteLine(err.Message) }}
"#,
        folder = folder.display()
    ));
    assert!(out.starts_with("12\nBAZZ_TEST_A\n"), "{out}");
    assert!(
        out.contains("true\n") && out.contains("does not exist"),
        "{out}"
    );
}
