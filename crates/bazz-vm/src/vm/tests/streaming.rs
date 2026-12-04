//! Lazy lines, the incremental writer and globs (spec chapters 24 and 25):
//! each message of their tables, and what a loop sees.

use std::fs;
use std::path::PathBuf;

use super::*;

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("bazz-stream-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).expect("a scratch folder");
    folder
}

fn io(body: &str) -> String {
    run(&format!("import Bazzulto.IO\n{body}"))
}

/// `setup`, then what `statement` throws, caught and printed as
/// `Class: message`.
fn thrown(setup: &str, statement: &str) -> String {
    io(&format!(
        "{setup}\ntry {{\n  {statement}\n}} catch (e: Error) {{\n  Console.WriteLine(\"{{typeof(e).Name}}: {{e.Message}}\")\n}}\n"
    ))
    .trim_end()
    .to_string()
}

#[test]
fn lines_come_as_read_all_lines_gives_them() {
    let folder = scratch("lines");
    fs::write(folder.join("a.txt"), b"\xEF\xBB\xBFone\r\ntwo\n\nlast").unwrap();
    fs::write(folder.join("empty.txt"), b"").unwrap();
    let out = io(&format!(
        r#"
var lines = (try File.ReadLines("{d}/a.txt")).OrThrow("no")
var seen: List<String> = []
for line in lines {{ seen.Add(line) }}
Console.WriteLine(seen)
for line in lines {{ Console.WriteLine("again") }}
var count = 0
for line in (try File.ReadLines("{d}/empty.txt")).OrThrow("no") {{ count += 1 }}
Console.WriteLine(count)
"#,
        d = folder.display()
    ));
    assert_eq!(out, "[\"one\", \"two\", \"\", \"last\"]\n0\n");
}

#[test]
fn a_loop_may_stop_early_and_the_next_one_goes_on() {
    let folder = scratch("early");
    fs::write(folder.join("a.txt"), "1\n2\n3\n").unwrap();
    let out = io(&format!(
        r#"
var lines = (try File.ReadLines("{d}/a.txt")).OrThrow("no")
for line in lines {{
  Console.WriteLine(line)
  break
}}
for line in lines {{ Console.WriteLine(line) }}
"#,
        d = folder.display()
    ));
    assert_eq!(out, "1\n2\n3\n");
}

#[test]
fn a_missing_file_fails_at_the_call_and_a_directory_too() {
    let folder = scratch("missing");
    let d = folder.display();
    assert_eq!(
        thrown("", &format!("File.ReadLines(\"{d}/none.txt\")")),
        format!("NotFoundError: \"{d}/none.txt\" does not exist")
    );
    assert_eq!(
        thrown("", &format!("File.ReadLines(\"{d}\")")),
        format!("IOError: \"{d}\" is a directory")
    );
}

#[test]
fn text_that_is_not_utf8_fails_at_its_line_and_ends_the_reader() {
    let folder = scratch("utf8");
    fs::write(folder.join("a.txt"), b"good\n\xFF\xFE\nnever\n").unwrap();
    let out = io(&format!(
        r#"
var lines = (try File.ReadLines("{d}/a.txt")).OrThrow("no")
try {{
  for line in lines {{ Console.WriteLine(line) }}
}} catch (e: FormatError) {{
  Console.WriteLine("{{typeof(e).Name}}: {{e.Message}}")
}}
for line in lines {{ Console.WriteLine("more") }}
"#,
        d = folder.display()
    ));
    assert_eq!(
        out,
        format!(
            "good\nFormatError: \"{}/a.txt\" is not UTF-8 text\n",
            folder.display()
        )
    );
}

#[test]
fn a_writer_writes_appends_flushes_and_closes_twice() {
    let folder = scratch("writer");
    let file = folder.join("w.txt");
    let out = io(&format!(
        r#"
function Work() throws {{
  var writer = (try File.OpenWrite("{f}")).OrThrow("open")
  defer writer.Close()
  writer.Write("a")
  writer.WriteLine(1)
  writer.WriteLine(null)
  writer.Flush()
  Console.WriteLine((try File.ReadAllText("{f}")).OrThrow("read").Length)
}}
var e = try Work()
var more = (try File.OpenAppend("{f}")).OrThrow("open")
more.Write("z")
more.Close()
more.Close()
Console.WriteLine((try File.ReadAllText("{f}")).OrThrow("read"))
"#,
        f = file.display()
    ));
    assert_eq!(out, "8\na1\nnull\nz\n");
}

#[test]
fn a_closed_writer_refuses_and_a_dropped_one_still_writes() {
    let folder = scratch("closed");
    let file = folder.join("c.txt");
    let open = format!(
        "var writer = (try File.OpenWrite(\"{}\")).OrThrow(\"open\")\nwriter.Close()",
        file.display()
    );
    let shown = format!("IOError: the writer of \"{}\" is closed", file.display());
    for statement in [
        "writer.Write(\"x\")",
        "writer.WriteLine(\"x\")",
        "writer.Flush()",
    ] {
        assert_eq!(thrown(&open, statement), shown);
    }
    io(&format!(
        "var forgotten = (try File.OpenWrite(\"{}\")).OrThrow(\"open\")\nforgotten.Write(\"kept\")\n",
        folder.join("g.txt").display()
    ));
    assert_eq!(fs::read_to_string(folder.join("g.txt")).unwrap(), "kept");
}

#[test]
fn opening_a_writer_fails_as_write_all_text_does() {
    let folder = scratch("open");
    let d = folder.display();
    assert_eq!(
        thrown("", &format!("File.OpenWrite(\"{d}\")")),
        format!("IOError: \"{d}\" is a directory")
    );
    assert_eq!(
        thrown("", &format!("File.OpenAppend(\"{d}/no/dir/f.txt\")")),
        format!("NotFoundError: \"{d}/no/dir/f.txt\" does not exist")
    );
}

fn tree(name: &str) -> PathBuf {
    let root = scratch(name);
    for dir in ["src/shapes", "src/.hidden", "docs", "empty"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for file in [
        "src/main.bazz",
        "src/shapes/circle.bazz",
        "src/.hidden/x.bazz",
        "src/.env",
        "docs/guide.md",
        "README.md",
        ".profile",
    ] {
        fs::write(root.join(file), "x").unwrap();
    }
    root
}

/// What `Directory.Glob` gives for `pattern` under `root`, without the
/// root, one path per line.
fn globbed(root: &std::path::Path, pattern: &str) -> Vec<String> {
    let d = root.display();
    let out = io(&format!(
        "var found = (try Directory.Glob(\"{d}/{pattern}\")).OrThrow(\"glob\")\nConsole.WriteLine(found.Join(\"\\n\"))\n"
    ));
    out.lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            line.strip_prefix(&format!("{d}/"))
                .unwrap_or(line)
                .to_string()
        })
        .collect()
}

#[test]
fn a_glob_lists_sorted_paths_in_the_form_of_the_pattern() {
    let root = tree("glob");
    assert_eq!(
        globbed(&root, "src/**/*.bazz"),
        ["src/main.bazz", "src/shapes/circle.bazz"]
    );
    assert_eq!(globbed(&root, "*"), ["README.md", "docs", "empty", "src"]);
    assert_eq!(globbed(&root, ".*"), [".profile"]);
    assert_eq!(globbed(&root, "src/.*"), ["src/.env", "src/.hidden"]);
    assert_eq!(
        globbed(&root, "src/**"),
        ["src/main.bazz", "src/shapes", "src/shapes/circle.bazz"]
    );
    assert_eq!(globbed(&root, "*/*.md"), ["docs/guide.md"]);
    assert_eq!(globbed(&root, "[dr]*"), ["docs"]);
    assert_eq!(globbed(&root, "src/main.bazz"), ["src/main.bazz"]);
    assert!(globbed(&root, "nothing/*").is_empty());
    assert!(globbed(&root, "README.md/*").is_empty());
    assert_eq!(globbed(&root, "**/guide.md"), ["docs/guide.md"]);
}

#[test]
fn a_glob_does_not_follow_links_with_double_star_and_an_empty_pattern_gives_nothing() {
    let root = tree("links");
    std::os::unix::fs::symlink(root.join("docs"), root.join("src/link")).unwrap();
    assert_eq!(globbed(&root, "src/*/guide.md"), ["src/link/guide.md"]);
    assert!(globbed(&root, "**/guide.md")
        .iter()
        .all(|path| path == "docs/guide.md"));
    let out = io("Console.WriteLine((try Directory.Glob(\"\")).OrThrow(\"glob\").Length)\n");
    assert_eq!(out, "0\n");
}

#[test]
fn a_directory_that_cannot_be_read_is_an_io_error_naming_it() {
    use std::os::unix::fs::PermissionsExt;
    let root = tree("denied");
    let locked = root.join("docs");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    // Running as root can read it anyway: the test only holds otherwise.
    if fs::read_dir(&locked).is_err() {
        let shown = thrown("", &format!("Directory.Glob(\"{}/*/*\")", root.display()));
        assert_eq!(
            shown,
            format!("IOError: access to \"{}\" is denied", locked.display())
        );
    }
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn path_match_works_on_text() {
    let out = io(r#"
Console.WriteLine(Path.Match("*.md", "README.md"))
Console.WriteLine(Path.Match("*.md", "docs/guide.md"))
Console.WriteLine(Path.Match("**/*.md", "docs/guide.md"))
Console.WriteLine(Path.Match("*", ".profile"))
"#);
    assert_eq!(out, "true\nfalse\ntrue\nfalse\n");
}
