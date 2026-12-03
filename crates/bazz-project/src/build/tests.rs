use super::*;
use crate::testing::{exe, library, tree};

const MAIN_BAZZ: &str = "Console.WriteLine(\"hi\")\n";
const LIB_BAZZ: &str = "namespace Lib\n";

fn errors(path: &Path) -> String {
    load(path).expect_err("the build fails").join("\n")
}

fn names(build: &Build) -> Vec<&str> {
    build.projects.iter().map(|p| p.name.as_str()).collect()
}

#[test]
fn orders_a_project_after_its_references() {
    let root = tree(
        "order",
        &[
            (
                "App/App.bazzproj",
                &exe("App", &["../Lib/Lib.bazzproj", "../Base/Base.bazzproj"]),
            ),
            ("App/main.bazz", MAIN_BAZZ),
            (
                "Lib/Lib.bazzproj",
                &library("Lib", &["../Base/Base.bazzproj"]),
            ),
            ("Base/Base.bazzproj", &library("Base", &[])),
        ],
    );
    let build = load(&root.join("App/App.bazzproj")).unwrap();
    assert_eq!(names(&build), ["Base", "Lib", "App"]);
    assert_eq!(build.startup, Some(2));
    assert_eq!(build.projects[2].references, [1, 0]);
    assert_eq!(build.with_references(1), [0, 1]);
    assert_eq!(build.with_references(2), [0, 1, 2]);
    assert!(build.solution.is_none());
}

#[test]
fn a_solution_runs_its_startup_or_its_only_exe() {
    let files = [
        ("App/App.bazzproj", exe("App", &["../Lib/Lib.bazzproj"])),
        ("App/main.bazz", MAIN_BAZZ.to_string()),
        ("Tool/Tool.bazzproj", exe("Tool", &[])),
        ("Tool/main.bazz", MAIN_BAZZ.to_string()),
        ("Lib/Lib.bazzproj", library("Lib", &[])),
    ];
    let mut with: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    with.push(("S.bazzsln", "projects = [\"App/App.bazzproj\", \"Tool/Tool.bazzproj\", \"Lib/Lib.bazzproj\"]\nstartup = \"Tool\"\n"));
    let root = tree("startup", &with);
    let build = load(&root.join("S.bazzsln")).unwrap();
    assert_eq!(names(&build), ["Lib", "App", "Tool"]);
    assert_eq!(build.startup, build.find("Tool"));

    with.pop();
    with.push((
        "S.bazzsln",
        "projects = [\"App/App.bazzproj\", \"Tool/Tool.bazzproj\", \"Lib/Lib.bazzproj\"]\n",
    ));
    let root = tree("startup-two-exes", &with);
    assert_eq!(load(&root.join("S.bazzsln")).unwrap().startup, None);

    let root = tree(
        "startup-one-exe",
        &[
            (
                "S.bazzsln",
                "projects = [\"Lib/Lib.bazzproj\", \"App/App.bazzproj\"]\n",
            ),
            ("App/App.bazzproj", &exe("App", &["../Lib/Lib.bazzproj"])),
            ("App/main.bazz", MAIN_BAZZ),
            ("Lib/Lib.bazzproj", &library("Lib", &[])),
        ],
    );
    let build = load(&root.join("S.bazzsln")).unwrap();
    assert_eq!(build.startup, build.find("App"));
}

#[test]
fn a_startup_that_names_no_exe_is_e0108() {
    let base = [
        ("App/App.bazzproj", exe("App", &[])),
        ("App/main.bazz", MAIN_BAZZ.to_string()),
        ("Lib/Lib.bazzproj", library("Lib", &[])),
    ];
    for (startup, message) in [
        (
            "Ap",
            "error[E0108]: `startup` names no project of the solution",
        ),
        ("Lib", "error[E0108]: `startup` names the library `Lib`"),
    ] {
        let sln = format!(
            "projects = [\"App/App.bazzproj\", \"Lib/Lib.bazzproj\"]\nstartup = \"{startup}\"\n"
        );
        let mut files: Vec<(&str, &str)> = base.iter().map(|(p, t)| (*p, t.as_str())).collect();
        files.push(("S.bazzsln", &sln));
        let root = tree(&format!("startup-{startup}"), &files);
        let found = errors(&root.join("S.bazzsln"));
        assert!(found.contains(message), "{found}");
    }
}

#[test]
fn a_path_that_leads_nowhere_is_e0104() {
    let root = tree(
        "nowhere",
        &[
            ("S.bazzsln", "projects = [\"App/App.bazzproj\", \"Gone/Gone.bazzproj\"]\n"),
            ("App/App.bazzproj", "name = \"App\"\nversion = \"1.0.0\"\nkind = \"exe\"\nsources = \"src\"\nexclude = [\"Old\"]\nreferences = [\"../Lib/Lib.bazzproj\"]\n"),
        ],
    );
    let found = errors(&root.join("S.bazzsln"));
    assert!(
        found.contains("error[E0104]: `Gone/Gone.bazzproj` does not exist"),
        "{found}"
    );
    assert!(
        found.contains("error[E0104]: `src` does not exist"),
        "{found}"
    );
    assert!(
        found.contains("error[E0104]: `Old` does not exist"),
        "{found}"
    );
    assert!(
        found.contains("error[E0104]: `../Lib/Lib.bazzproj` does not exist"),
        "{found}"
    );
    assert!(
        !found.contains("E0109"),
        "no main.bazz to look for without a sources folder"
    );
}

#[test]
fn a_cycle_is_e0105_and_names_every_project_in_it() {
    let root = tree(
        "cycle",
        &[
            ("App/App.bazzproj", &exe("App", &["../A/A.bazzproj"])),
            ("App/main.bazz", MAIN_BAZZ),
            ("A/A.bazzproj", &library("A", &["../B/B.bazzproj"])),
            ("B/B.bazzproj", &library("B", &["../A/A.bazzproj"])),
            ("Self/Self.bazzproj", &library("Self", &["Self.bazzproj"])),
        ],
    );
    let found = errors(&root.join("App/App.bazzproj"));
    assert!(
        found.contains("error[E0105]: projects reference each other in a cycle: A -> B -> A"),
        "{found}"
    );
    assert!(
        found.contains("B.bazzproj:4:"),
        "it points at the reference in B: {found}"
    );
    let found = errors(&root.join("Self/Self.bazzproj"));
    assert!(found.contains("in a cycle: Self -> Self"), "{found}");
}

#[test]
fn two_projects_with_one_name_is_e0106() {
    let root = tree(
        "same-name",
        &[
            (
                "App/App.bazzproj",
                &exe("App", &["../One/Lib.bazzproj", "../Two/Lib.bazzproj"]),
            ),
            ("App/main.bazz", MAIN_BAZZ),
            ("One/Lib.bazzproj", &library("Lib", &[])),
            ("Two/Lib.bazzproj", &library("Lib", &[])),
        ],
    );
    let found = errors(&root.join("App/App.bazzproj"));
    assert!(
        found.contains("error[E0106]: two projects are called `Lib`"),
        "{found}"
    );
}

#[test]
fn a_reference_to_an_exe_is_e0107() {
    let root = tree(
        "exe-reference",
        &[
            ("App/App.bazzproj", &exe("App", &["../Tool/Tool.bazzproj"])),
            ("App/main.bazz", MAIN_BAZZ),
            ("Tool/Tool.bazzproj", &exe("Tool", &[])),
            ("Tool/main.bazz", MAIN_BAZZ),
        ],
    );
    let found = errors(&root.join("App/App.bazzproj"));
    assert!(
        found.contains("error[E0107]: `Tool` is an exe, and only a library can be referenced"),
        "{found}"
    );
}

#[test]
fn main_bazz_must_be_in_an_exe_and_not_in_a_library() {
    let root = tree(
        "main-bazz",
        &[
            ("App/App.bazzproj", &exe("App", &["../Lib/Lib.bazzproj"])),
            ("App/Other.bazz", LIB_BAZZ),
            ("Lib/Lib.bazzproj", &library("Lib", &[])),
            ("Lib/main.bazz", MAIN_BAZZ),
        ],
    );
    let found = errors(&root.join("App/App.bazzproj"));
    assert!(
        found.contains("error[E0109]: the exe `App` has no main.bazz"),
        "{found}"
    );
    assert!(
        found.contains("error[E0110]: the library `Lib` has a main.bazz"),
        "{found}"
    );
}

#[test]
fn a_reference_outside_the_solution_is_e0111() {
    let root = tree(
        "outside",
        &[
            ("S.bazzsln", "projects = [\"App/App.bazzproj\"]\n"),
            ("App/App.bazzproj", &exe("App", &["../Lib/Lib.bazzproj"])),
            ("App/main.bazz", MAIN_BAZZ),
            ("Lib/Lib.bazzproj", &library("Lib", &[])),
        ],
    );
    let found = errors(&root.join("S.bazzsln"));
    assert!(found.contains("error[E0111]: `"), "{found}");
    assert!(
        found.contains("help: add it to the solution: `bazz sln add"),
        "{found}"
    );
}

#[test]
fn a_malformed_file_reports_with_its_path() {
    let root = tree(
        "malformed",
        &[("App/App.bazzproj", "name = \"App\"\nkind = \"exe\"\n")],
    );
    let found = errors(&root.join("App/App.bazzproj"));
    assert!(
        found.starts_with("error[E0101]: the project file has no `version`"),
        "{found}"
    );
    assert!(found.contains("App/App.bazzproj:1:1"), "{found}");
}

#[test]
fn tidy_folds_dots_for_messages() {
    assert_eq!(
        tidy(Path::new("App/../Lib/./Lib.bazzproj")),
        Path::new("Lib/Lib.bazzproj")
    );
    assert_eq!(tidy(Path::new("../x")), Path::new("../x"));
    assert_eq!(tidy(Path::new("")), Path::new("."));
    assert_eq!(tidy(Path::new("./main.bazz")), Path::new("main.bazz"));
}

#[test]
fn runnable_needs_an_exe_and_a_startup_when_there_are_several() {
    let root = tree(
        "runnable",
        &[
            (
                "S.bazzsln",
                "projects = [\"A/A.bazzproj\", \"B/B.bazzproj\"]\n",
            ),
            ("A/A.bazzproj", &exe("A", &[])),
            ("A/main.bazz", MAIN_BAZZ),
            ("B/B.bazzproj", &exe("B", &[])),
            ("B/main.bazz", MAIN_BAZZ),
            ("Lib/Lib.bazzproj", &library("Lib", &[])),
        ],
    );
    let message = load(&root.join("S.bazzsln"))
        .unwrap()
        .runnable()
        .unwrap_err();
    assert!(
        message.contains("error[E0108]: the solution does not say which project `bazz run` runs"),
        "{message}"
    );
    assert!(
        message.contains("help: say which one runs: `startup = \"A\"`"),
        "{message}"
    );
    let message = load(&root.join("Lib/Lib.bazzproj"))
        .unwrap()
        .runnable()
        .unwrap_err();
    assert!(message.starts_with("bazz: `Lib` is a library"), "{message}");
    let build = load(&root.join("A/A.bazzproj")).unwrap();
    assert_eq!(build.runnable(), Ok(0));
}
