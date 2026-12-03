//! Tests for the library's declaration files: the list matches the
//! folder, each file declares the type it is named after, and everything
//! is documented.

use super::*;

#[test]
fn every_file_in_the_folder_is_compiled_in() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library/Bazzulto");
    fn walk(folder: &std::path::Path, prefix: &str, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).expect("a folder of the library") {
            let entry = entry.expect("an entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                walk(&entry.path(), &format!("{prefix}{name}/"), found);
            } else if name.ends_with(".bazz") {
                found.push(format!("{prefix}{name}"));
            }
        }
    }
    let mut on_disk = Vec::new();
    walk(std::path::Path::new(folder), "Bazzulto/", &mut on_disk);
    let mut listed: Vec<String> = SOURCES
        .iter()
        .chain(PROGRAM_SOURCES)
        .map(|(path, _)| path.to_string())
        .collect();
    on_disk.sort();
    listed.sort();
    assert_eq!(on_disk, listed);
}

#[test]
fn each_file_declares_the_type_it_is_named_after() {
    for file in &files()[..SOURCES.len()] {
        let namespace = file.file.namespace.as_ref().expect("a namespace line");
        assert_eq!(
            namespace.span.text(file.source),
            "Bazzulto",
            "{}",
            file.path
        );
        let types: Vec<&Item> = file
            .file
            .items
            .iter()
            .filter(|item| !matches!(item, Item::Statement(_)))
            .collect();
        assert_eq!(types.len(), 1, "{}", file.path);
        let declared = Declared {
            file,
            item: types[0],
        };
        assert_eq!(format!("Bazzulto/{}.bazz", declared.name()), file.path);
    }
}

#[test]
fn every_type_and_member_has_a_summary() {
    for declared in all_declarations().filter(|declared| !declared.name().starts_with("Test")) {
        let (doc, members): (_, Vec<(&str, Option<&ast::Doc>)>) = match declared.item {
            Item::Class(class) => (
                &class.doc,
                class
                    .members
                    .iter()
                    .filter(|member| !matches!(member, Member::Field(_)))
                    .map(|member| {
                        (
                            member_name(declared.file.source, member),
                            member_doc(member),
                        )
                    })
                    .collect(),
            ),
            Item::Interface(interface) => (
                &interface.doc,
                interface
                    .methods
                    .iter()
                    .map(|method| (method.name.text(declared.file.source), method.doc.as_ref()))
                    .chain(interface.properties.iter().map(|property| {
                        (
                            property.name.text(declared.file.source),
                            property.doc.as_ref(),
                        )
                    }))
                    .collect(),
            ),
            _ => continue,
        };
        let name = declared.name();
        assert!(
            doc.as_ref().is_some_and(|doc| !doc.summary.is_empty()),
            "{name}"
        );
        for (member, doc) in members {
            assert!(
                doc.is_some_and(|doc| !doc.summary.is_empty()),
                "{name}.{member}"
            );
        }
    }
}

fn member_doc(member: &Member) -> Option<&ast::Doc> {
    match member {
        Member::Method(function) => function.doc.as_ref(),
        Member::Property(property) => property.doc.as_ref(),
        Member::Constructor(constructor) => constructor.doc.as_ref(),
        Member::Field(field) => field.doc.as_ref(),
        Member::Const(constant) => constant.doc.as_ref(),
        Member::Indexer(indexer) => indexer.doc.as_ref(),
    }
}

#[test]
fn a_member_is_found_through_its_base_class() {
    let names: Vec<&str> = members("IndexError")
        .into_iter()
        .map(|(declared, member)| member_name(declared.file.source, member))
        .collect();
    assert_eq!(names[0], "new");
    assert!(names.contains(&"Message"));
    assert!(declared("Int64").is_some_and(|declared| declared.name() == "Int"));
}

#[test]
fn the_keys_name_each_member_once() {
    let keys = member_keys();
    assert!(keys.contains(&"String.Upper".to_string()));
    assert!(keys.contains(&"Error.new".to_string()));
    assert_eq!(keys.iter().filter(|key| *key == "List.Count").count(), 1);
}

#[test]
fn the_program_files_declare_one_type_in_the_namespace_of_their_folder() {
    for file in program_files() {
        let namespace = file.file.namespace.as_ref().expect("a namespace line");
        let written = namespace.span.text(file.source);
        let folder = file.path.rsplit_once('/').expect("a folder").0;
        assert_eq!(written, folder.replace('/', "."), "{}", file.path);
        let types = file
            .file
            .items
            .iter()
            .filter(|item| !matches!(item, Item::Statement(_)))
            .count();
        assert_eq!(types, 1, "{}", file.path);
    }
}

#[test]
fn the_program_files_give_no_diagnostic_of_their_own() {
    let result = crate::check(&[crate::SourceFile {
        path: "main.bazz".into(),
        source: String::new(),
    }]);
    let rendered: Vec<String> = result
        .diagnostics
        .iter()
        .map(|found| {
            let file = &result.files[found.file];
            found.diagnostic.render(&file.path, &file.source)
        })
        .collect();
    assert!(rendered.is_empty(), "{}", rendered.join("\n"));
}
