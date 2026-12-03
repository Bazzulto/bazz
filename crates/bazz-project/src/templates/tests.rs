use super::*;
use crate::testing::{library, tree};

#[test]
fn every_template_reads_back_as_a_valid_file() {
    let console = read_project(&console_project("App")).unwrap();
    assert_eq!(
        (console.name.text.as_str(), console.kind),
        ("App", crate::Kind::Exe)
    );
    let lib = read_project(&library_project("MyApp.Geometry")).unwrap();
    assert_eq!(lib.kind, crate::Kind::Library);
    assert!(read_solution(&solution("Shapes"))
        .unwrap()
        .projects
        .is_empty());
    assert!(library_class("MyApp.Geometry").starts_with("namespace MyApp.Geometry\n"));
}

#[test]
fn create_refuses_a_bad_name_and_never_overwrites() {
    let root = tree("create", &[("App/keep.txt", "mine")]);
    let error = create(Template::Console, "my-app", &root).unwrap_err();
    assert!(
        error.starts_with("bazz: `my-app` cannot name a project"),
        "{error}"
    );
    let error = create(Template::Console, "App", &root).unwrap_err();
    assert!(error.starts_with("bazz: `App` exists already"), "{error}");
    assert_eq!(
        fs::read_to_string(root.join("App/keep.txt")).unwrap(),
        "mine"
    );
    let written = create(Template::Library, "Lib", &root).unwrap();
    assert_eq!(
        written,
        [Path::new("Lib/Lib.bazzproj"), Path::new("Lib/Greeter.bazz")]
    );
    assert_eq!(Template::named("sln"), Some(Template::Solution));
    assert_eq!(Template::named("web"), None);
}

#[test]
fn add_rewrites_only_the_projects_array() {
    let root = tree(
        "add",
        &[
            (
                "S.bazzsln",
                "# mine\nprojects = [\"A/A.bazzproj\"] # listed\nstartup = \"A\"\n",
            ),
            ("A/A.bazzproj", &library("A", &[])),
            ("B/B.bazzproj", &library("B", &[])),
            ("C/C.bazzproj", "name = \"C\"\n"),
            ("notes.txt", ""),
        ],
    );
    let solution = root.join("S.bazzsln");
    // Paths are taken from the solution's folder, as `bazz sln add` gives
    // them from the folder it runs in.
    let message = add_to_solution(&solution, Path::new("./B/B.bazzproj")).unwrap();
    assert!(message.starts_with("added B/B.bazzproj to "), "{message}");
    assert_eq!(
        fs::read_to_string(&solution).unwrap(),
        "# mine\nprojects = [\n  \"A/A.bazzproj\",\n  \"B/B.bazzproj\",\n] # listed\nstartup = \"A\"\n"
    );
    let message = add_to_solution(&solution, Path::new("A/../A/A.bazzproj")).unwrap();
    assert!(message.contains("already"), "{message}");
    let error = add_to_solution(&solution, Path::new("notes.txt")).unwrap_err();
    assert!(
        error.starts_with("bazz: `notes.txt` is not a project file"),
        "{error}"
    );
    let error = add_to_solution(&solution, Path::new("C/C.bazzproj")).unwrap_err();
    assert!(
        error.contains("error[E0101]"),
        "a project that does not read is not added: {error}"
    );
    let error = add_to_solution(&solution, Path::new("D/D.bazzproj")).unwrap_err();
    assert!(
        error.starts_with("bazz: cannot read D/D.bazzproj"),
        "{error}"
    );
}
