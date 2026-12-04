//! Every ```bazz block of the chapters about the library (18 and 22 to 27)
//! is a whole program that `bazz check` accepts, so an example that drifts
//! from the library fails here and not in a reader's hands.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const CHAPTERS: &[&str] = &[
    "18-text",
    "22-processes",
    "23-terminal-and-signals",
    "24-streaming-files",
    "25-globs",
    "26-json",
    "27-command-line",
];

fn examples(chapter: &str) -> Vec<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../spec/{chapter}.md"));
    let text = fs::read_to_string(path).expect("the chapter");
    let mut found = Vec::new();
    let mut open: Option<String> = None;
    for line in text.lines() {
        match (&mut open, line) {
            (None, "```bazz") => open = Some(String::new()),
            (Some(_), "```") => found.push(open.take().expect("an open block")),
            (Some(block), _) => {
                block.push_str(line);
                block.push('\n');
            }
            (None, _) => {}
        }
    }
    found
}

#[test]
fn the_examples_of_the_library_chapters_check() {
    let mut failures = Vec::new();
    for chapter in CHAPTERS {
        for (index, source) in examples(chapter).iter().enumerate() {
            let path =
                PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{chapter}-{index}.bazz"));
            fs::write(&path, source).expect("a scratch file");
            let output = Command::new(env!("CARGO_BIN_EXE_bazz"))
                .arg("check")
                .arg(&path)
                .output()
                .expect("the bazz binary starts");
            if !output.status.success() {
                let shown = String::from_utf8_lossy(&output.stderr);
                failures.push(format!("{chapter}, example {}:\n{shown}", index + 1));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
