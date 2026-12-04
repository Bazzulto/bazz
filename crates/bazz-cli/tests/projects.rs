//! Project tests: run `bazz check` and `bazz run` on the sample solutions
//! in tests/projects/, and `bazz new` against its snapshots in tests/new/.
//!
//! The format is in tests/README.md, "Projects". In short: each folder of
//! tests/projects/ is a solution, and `check.err`, `run.out` and `run.err`
//! hold what `bazz check` and `bazz run`, typed in that folder with no
//! argument, must print. A missing file means "prints nothing".

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn tests_directory() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests")
}

fn bazz(arguments: &[&str], folder: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bazz"))
        .args(arguments)
        .current_dir(folder)
        .output()
        .expect("the bazz binary starts")
}

fn read_or_empty(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

/// Compares one command's output with its expected files. An expected
/// stderr means the command must fail.
fn compare(case: &Path, command: &str, failures: &mut Vec<String>) {
    let output = bazz(&[command], case);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let expected_stdout = read_or_empty(&case.join(format!("{command}.out")));
    let expected_stderr = read_or_empty(&case.join(format!("{command}.err")));
    if stdout != expected_stdout
        || stderr != expected_stderr
        || output.status.success() != expected_stderr.is_empty()
    {
        failures.push(format!(
            "bazz {command} in {}\n--- expected stdout\n{expected_stdout}--- got\n{stdout}--- expected stderr\n{expected_stderr}--- got\n{stderr}--- status {}",
            case.display(),
            output.status
        ));
    }
}

#[test]
fn every_sample_solution_checks_and_runs_as_expected() {
    let mut cases: Vec<PathBuf> = fs::read_dir(tests_directory().join("projects"))
        .expect("tests/projects/ exists")
        .map(|entry| entry.expect("readable directory entry").path())
        .filter(|path| path.is_dir())
        .collect();
    cases.sort();
    assert!(
        cases.len() >= 4,
        "the sample solutions are in tests/projects/"
    );
    let mut failures = Vec::new();
    for case in &cases {
        compare(case, "check", &mut failures);
        compare(case, "run", &mut failures);
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// A fresh, empty folder for one test.
fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir()
        .join("bazz-cli-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Every file under `folder`, by its path from it.
fn files_under(folder: &Path, from: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files_under(&path, from, found);
        } else {
            found.push(path.strip_prefix(from).unwrap().to_path_buf());
        }
    }
}

/// `bazz new` and `bazz sln add` write exactly the snapshots in
/// tests/new/, and what they write checks clean and runs.
#[test]
fn bazz_new_writes_its_snapshots() {
    let folder = scratch("new");
    let steps: [&[&str]; 4] = [
        &["new", "sln", "Shapes"],
        &["new", "console", "App"],
        &["new", "library", "Geometry"],
        &[
            "sln",
            "add",
            "App/App.bazzproj",
            "Geometry/Geometry.bazzproj",
        ],
    ];
    let mut printed = String::new();
    for step in steps {
        let output = bazz(step, &folder);
        assert!(
            output.status.success(),
            "bazz {step:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        printed.push_str(&String::from_utf8_lossy(&output.stdout));
    }
    assert_eq!(
        printed,
        "created Shapes.bazzsln\ncreated App/App.bazzproj\ncreated App/main.bazz\n\
         created Geometry/Geometry.bazzproj\ncreated Geometry/Greeter.bazz\n\
         added App/App.bazzproj to Shapes.bazzsln\nadded Geometry/Geometry.bazzproj to Shapes.bazzsln\n"
    );

    let snapshots = tests_directory().join("new");
    let (mut written, mut expected) = (Vec::new(), Vec::new());
    files_under(&folder, &folder, &mut written);
    files_under(&snapshots, &snapshots, &mut expected);
    written.sort();
    expected.sort();
    assert_eq!(written, expected);
    for file in &expected {
        assert_eq!(
            read_or_empty(&folder.join(file)),
            read_or_empty(&snapshots.join(file)),
            "{} differs from its snapshot",
            file.display()
        );
    }

    let check = bazz(&["check"], &folder);
    assert!(
        check.status.success() && check.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );
    let run = bazz(&["run"], &folder);
    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello, world!\n");

    // Adding again changes nothing; making a project that exists fails.
    let again = bazz(&["sln", "add", "App/App.bazzproj"], &folder);
    assert_eq!(
        String::from_utf8_lossy(&again.stdout),
        "App/App.bazzproj is in Shapes.bazzsln already\n"
    );
    let taken = bazz(&["new", "console", "App"], &folder);
    assert!(!taken.status.success());
    assert!(String::from_utf8_lossy(&taken.stderr).starts_with("bazz: `App` exists already"));
}

/// A program of loose `.bazz` files is still a program: projects add a
/// way, they take none away.
#[test]
fn files_and_folders_still_run_without_a_project() {
    let golden = tests_directory().join("golden");
    let output = bazz(&["run", "01-hello.bazz"], &golden);
    assert!(output.status.success());
    let folder = scratch("no-project");
    let output = bazz(&["run"], &folder);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr)
        .starts_with("bazz: this folder has no project or solution file"));
}

/// `bazz run App.bazzproj a b`, and the same on a solution, hand what
/// follows the project file to `Environment.Args` (spec chapter 16), even
/// a word that ends in `.bazz`.
#[test]
fn bazz_run_on_a_project_or_a_solution_passes_the_arguments() {
    let folder = scratch("project-arguments");
    for step in [
        &["new", "sln", "Demo"][..],
        &["new", "console", "App"],
        &["sln", "add", "App/App.bazzproj"],
    ] {
        let made = bazz(step, &folder);
        assert!(
            made.status.success(),
            "{}",
            String::from_utf8_lossy(&made.stderr)
        );
    }
    let demo = folder.clone();
    let mut main = None;
    let mut found = Vec::new();
    files_under(&demo, &demo, &mut found);
    for path in &found {
        if path.file_name().is_some_and(|name| name == "main.bazz") {
            main = Some(demo.join(path));
        }
    }
    let main = main.expect("the new solution has a main.bazz");
    fs::write(&main, "Console.WriteLine(Environment.Args)\n").unwrap();
    let project = found
        .iter()
        .find(|path| path.extension().is_some_and(|e| e == "bazzproj"))
        .expect("a project file");
    let solution = found
        .iter()
        .find(|path| path.extension().is_some_and(|e| e == "bazzsln"))
        .expect("a solution file");
    for file in [project, solution] {
        let output = bazz(&["run", file.to_str().unwrap(), "Ana", "notes.bazz"], &demo);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "[\"Ana\", \"notes.bazz\"]\n",
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let output = bazz(&["run"], &demo);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "[]\n");
}

/// `bazz run -- list`: no program, then `--`, then the program's
/// arguments, runs the project of the current folder (`bazz help`).
#[test]
fn bazz_run_dashes_without_a_program_runs_the_project_of_the_folder() {
    let folder = scratch("run-dashes");
    let made = bazz(&["new", "console", "App"], &folder);
    assert!(made.status.success());
    let app = folder.join("App");
    fs::write(
        app.join("main.bazz"),
        "Console.WriteLine(Environment.Args)\n",
    )
    .unwrap();
    let output = bazz(&["run", "--", "list", "--all"], &app);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "[\"list\", \"--all\"]\n",
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
