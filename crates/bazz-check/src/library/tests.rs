//! Tests for the library's declaration files: the list matches the
//! folder, each file declares the type it is named after, and everything
//! is documented.

use super::*;

#[test]
fn every_file_in_the_folder_is_compiled_in() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library/Bazzulto");
    let mut on_disk: Vec<String> = std::fs::read_dir(folder)
        .expect("library/Bazzulto")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".bazz"))
        .map(|name| format!("Bazzulto/{name}"))
        .collect();
    let mut listed: Vec<String> = SOURCES.iter().map(|(path, _)| path.to_string()).collect();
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
    for declared in declarations().take_while(|declared| !declared.name().starts_with("Test")) {
        let (doc, members): (_, Vec<(&str, Option<&ast::Doc>)>) = match declared.item {
            Item::Class(class) => (
                &class.doc,
                class
                    .members
                    .iter()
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
