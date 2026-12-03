use super::*;

fn codes_and_messages(found: Vec<Diagnostic>) -> Vec<(&'static str, String)> {
    found.into_iter().map(|d| (d.code, d.message)).collect()
}

fn project_errors(source: &str) -> Vec<(&'static str, String)> {
    codes_and_messages(read_project(source).expect_err("a mistake"))
}

fn solution_errors(source: &str) -> Vec<(&'static str, String)> {
    codes_and_messages(read_solution(source).expect_err("a mistake"))
}

#[test]
fn reads_a_project_with_its_defaults() {
    let project = read_project("name = \"App\"\nversion = \"1.2.3\"\nkind = \"exe\"\n").unwrap();
    assert_eq!(project.name.text, "App");
    assert_eq!(project.version.text, "1.2.3");
    assert_eq!(project.kind, Kind::Exe);
    assert_eq!(project.sources.text, ".");
    assert!(project.exclude.is_empty() && project.references.is_empty());
}

#[test]
fn reads_every_key_of_a_project() {
    let source = "name = \"MyApp.Geometry\"\nversion = \"0.1.0-beta.1\"\nkind = \"library\"\nsources = \"src\"\nexclude = [\"Old\"]\nreferences = [\"../Lib/Lib.bazzproj\"]\n";
    let project = read_project(source).unwrap();
    assert_eq!(project.kind, Kind::Library);
    assert_eq!(project.sources.text, "src");
    assert_eq!(project.exclude[0].text, "Old");
    assert_eq!(project.references[0].text, "../Lib/Lib.bazzproj");
    assert_eq!(
        project.references[0].span.text(source),
        "\"../Lib/Lib.bazzproj\""
    );
}

#[test]
fn a_missing_key_is_e0101_one_per_key() {
    assert_eq!(
        project_errors("name = \"App\"\n"),
        [
            ("E0101", "the project file has no `version`".to_string()),
            ("E0101", "the project file has no `kind`".to_string()),
        ]
    );
    assert_eq!(
        solution_errors("startup = \"App\"\n"),
        [("E0101", "the solution file has no `projects`".to_string())]
    );
}

#[test]
fn an_unknown_key_or_table_is_e0102_with_a_suggestion() {
    let found = read_project("[project]\nnmae = \"App\"\nversion = \"1.0.0\"\nkind = \"exe\"\n")
        .expect_err("mistakes");
    assert_eq!(found[0].code, "E0101");
    assert_eq!(found[1].message, "a project file has no tables");
    assert_eq!(found[2].message, "`nmae` is not a key of a project file");
    assert!(found[2]
        .help
        .as_deref()
        .unwrap()
        .starts_with("did you mean `name`?"));
    assert_eq!(
        solution_errors("projects = []\nstart = \"App\"\n"),
        [(
            "E0102",
            "`start` is not a key of a solution file".to_string()
        )]
    );
}

#[test]
fn a_value_of_the_wrong_type_or_shape_is_e0103() {
    let source =
        "name = \"my-app\"\nversion = 1\nkind = \"program\"\nexclude = \"Old\"\nreferences = [2]\n";
    assert_eq!(
        project_errors(source),
        [
            (
                "E0103",
                "`name` must be a name like `App` or `MyApp.Geometry`".to_string()
            ),
            ("E0103", "`version` must be a string".to_string()),
            ("E0103", "`kind` must be `exe` or `library`".to_string()),
            ("E0103", "`exclude` must be an array of strings".to_string()),
            (
                "E0103",
                "each element of `references` must be a string".to_string()
            ),
        ]
    );
    assert_eq!(
        project_errors("name = \"App\"\nversion = \"1.0\"\nkind = \"exe\"\n"),
        [(
            "E0103",
            "`version` must be three numbers, like `1.0.0`".to_string()
        )]
    );
    assert_eq!(
        solution_errors("projects = \"App.bazzproj\"\nstartup = [\"App\"]\n"),
        [
            (
                "E0103",
                "`projects` must be an array of strings".to_string()
            ),
            ("E0103", "`startup` must be a string".to_string()),
        ]
    );
}

#[test]
fn a_file_that_is_not_toml_is_e0100() {
    assert_eq!(project_errors("name = App\n")[0].0, "E0100");
    assert_eq!(solution_errors("projects = [\n")[0].0, "E0100");
}

#[test]
fn reads_a_solution() {
    let source = "projects = [\"App/App.bazzproj\", \"Lib/Lib.bazzproj\"]\nstartup = \"App\"\n";
    let solution = read_solution(source).unwrap();
    assert_eq!(solution.projects.len(), 2);
    assert_eq!(solution.startup.unwrap().text, "App");
    assert!(solution.projects_span.text(source).starts_with('['));
}

#[test]
fn names_and_versions() {
    assert!(is_project_name("App") && is_project_name("My.App2_x"));
    assert!(!is_project_name("2App") && !is_project_name("A..B") && !is_project_name(""));
    assert!(is_version("0.1.0") && is_version("10.20.30-rc.1"));
    assert!(!is_version("1.0") && !is_version("1.0.x") && !is_version("1.0.0-"));
}
