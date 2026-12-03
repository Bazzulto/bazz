use super::*;
use crate::build::load;
use crate::testing::{exe, library, tree};

/// The codes of what checking project `name` of the build at `file`
/// reports, in order.
fn codes(root: &Path, file: &str, name: &str) -> Vec<&'static str> {
    let build = load(&root.join(file)).unwrap();
    let checked = check(&build, build.find(name).unwrap()).unwrap();
    checked
        .result
        .diagnostics
        .iter()
        .map(|d| d.diagnostic.code)
        .collect()
}

const GEOMETRY: &str = "namespace Geometry\n\npublic function Square(x: Int) Int {\n  return x * x\n}\n\nfunction Secret() Int {\n  return 42\n}\n";

#[test]
fn an_exe_uses_what_its_library_makes_public() {
    let root = tree(
        "public",
        &[
            (
                "App/App.bazzproj",
                &exe("App", &["../Geometry/Geometry.bazzproj"]),
            ),
            (
                "App/main.bazz",
                "import Geometry\n\nConsole.WriteLine(Square(3))\n",
            ),
            ("Geometry/Geometry.bazzproj", &library("Geometry", &[])),
            ("Geometry/Math.bazz", GEOMETRY),
        ],
    );
    assert_eq!(codes(&root, "App/App.bazzproj", "App"), Vec::<&str>::new());
    let build = load(&root.join("App/App.bazzproj")).unwrap();
    let program = program(&build, 1).unwrap();
    assert_eq!(program.projects, [0, 1]);
    assert_eq!(program.files[0].path, "Math.bazz");
    assert_eq!(program.files[1].path, "main.bazz");
    assert!(program.names[1].ends_with("App/main.bazz"));
}

#[test]
fn internal_stays_in_its_project() {
    let root = tree(
        "internal",
        &[
            (
                "App/App.bazzproj",
                &exe("App", &["../Geometry/Geometry.bazzproj"]),
            ),
            (
                "App/main.bazz",
                "import Geometry\n\nConsole.WriteLine(Secret())\n",
            ),
            ("Geometry/Geometry.bazzproj", &library("Geometry", &[])),
            ("Geometry/Math.bazz", GEOMETRY),
        ],
    );
    assert_eq!(codes(&root, "App/App.bazzproj", "App"), ["E0021"]);
}

#[test]
fn a_namespace_in_two_projects_is_e0112() {
    let root = tree(
        "two-namespaces",
        &[
            (
                "App/App.bazzproj",
                &exe("App", &["../Geometry/Geometry.bazzproj"]),
            ),
            ("App/main.bazz", "Console.WriteLine(1)\n"),
            (
                "App/Extra.bazz",
                "namespace Geometry\n\nfunction Cube(x: Int) Int {\n  return x * x * x\n}\n",
            ),
            ("Geometry/Geometry.bazzproj", &library("Geometry", &[])),
            ("Geometry/Math.bazz", GEOMETRY),
        ],
    );
    let build = load(&root.join("App/App.bazzproj")).unwrap();
    let checked = check(&build, 1).unwrap();
    let messages = render(&checked).join("\n");
    assert!(
        messages.contains("error[E0112]: the namespace `Geometry` is declared by two projects"),
        "{messages}"
    );
    assert!(messages.contains("App/Extra.bazz:1:"), "{messages}");
    assert!(messages.contains("namespace App.Geometry"), "{messages}");
}

#[test]
fn a_library_file_without_a_namespace_is_e0113_instead_of_w0004() {
    let root = tree(
        "no-namespace",
        &[
            ("Lib/Lib.bazzproj", &library("Lib", &[])),
            (
                "Lib/Tools.bazz",
                "public function One() Int {\n  return 1\n}\n",
            ),
        ],
    );
    assert_eq!(codes(&root, "Lib/Lib.bazzproj", "Lib"), ["E0113"]);
}

#[test]
fn sources_leave_out_excluded_paths_and_other_projects() {
    let root = tree(
        "sources",
        &[
            ("App.bazzproj", "name = \"App\"\nversion = \"1.0.0\"\nkind = \"exe\"\nsources = \"src\"\nexclude = [\"Old\", \"Draft.bazz\"]\n"),
            ("src/main.bazz", "Console.WriteLine(1)\n"),
            ("src/Old/Broken.bazz", "this is not Bazz\n"),
            ("src/Draft.bazz", "this is not Bazz either\n"),
            ("src/Nested/Nested.bazzproj", &library("Nested", &[])),
            ("src/Nested/Thing.bazz", "neither is this\n"),
        ],
    );
    let build = load(&root.join("App.bazzproj")).unwrap();
    let program = program(&build, 0).unwrap();
    let paths: Vec<&str> = program.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["main.bazz"]);
}

#[test]
fn check_build_checks_each_project_once_and_skips_what_depends_on_a_broken_one() {
    let root = tree(
        "check-build",
        &[
            ("S.bazzsln", "projects = [\"App/App.bazzproj\", \"Lib/Lib.bazzproj\", \"Other/Other.bazzproj\"]\n"),
            ("App/App.bazzproj", &exe("App", &["../Lib/Lib.bazzproj"])),
            ("App/main.bazz", "Console.WriteLine(missing)\n"),
            ("Lib/Lib.bazzproj", &library("Lib", &[])),
            ("Lib/Lib.bazz", "namespace Lib\n\nfunction F() Int {\n  return nothing\n}\n"),
            ("Other/Other.bazzproj", &library("Other", &[])),
            ("Other/Other.bazz", "namespace Other\n\nimport Lib\n"),
        ],
    );
    let build = load(&root.join("S.bazzsln")).unwrap();
    let report = check_build(&build).unwrap();
    assert!(report.has_errors);
    // Lib's mistake once; App is skipped, so `missing` is not reported.
    assert_eq!(report.messages.len(), 2, "{}", report.messages.join("\n"));
    assert!(report.messages[0].contains("`nothing`"));
    // Other does not reference Lib, so it cannot import it.
    assert!(
        report.messages[1].contains("error[E0020]"),
        "{}",
        report.messages[1]
    );
}
