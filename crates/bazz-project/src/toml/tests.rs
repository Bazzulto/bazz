use super::*;

fn ok(source: &str) -> Document {
    parse(source).unwrap_or_else(|d| panic!("{}", d.render("test.toml", source)))
}

fn error(source: &str) -> String {
    match parse(source) {
        Ok(document) => panic!("expected an error, got {document:?}"),
        Err(diagnostic) => {
            assert_eq!(diagnostic.code, "E0100");
            diagnostic.message
        }
    }
}

#[test]
fn reads_strings_arrays_and_comments() {
    let source = "# a project\nname = \"App\" # trailing\n\nreferences = [\n  \"../Lib/Lib.bazzproj\", # one\n  'C:\\raw',\n]\n";
    let document = ok(source);
    assert_eq!(document.entries.len(), 2);
    assert_eq!(document.entries[0].key, "name");
    assert_eq!(document.entries[0].value, Value::String("App".into()));
    assert_eq!(document.entries[0].span.text(source), "\"App\"");
    let Value::Array(elements) = &document.entries[1].value else {
        panic!("an array");
    };
    assert_eq!(
        elements[0].value,
        Value::String("../Lib/Lib.bazzproj".into())
    );
    assert_eq!(elements[1].value, Value::String("C:\\raw".into()));
    assert_eq!(elements[1].span.text(source), "'C:\\raw'");
}

#[test]
fn reads_escapes_quoted_and_dotted_keys_and_crlf() {
    let document = ok("\"my key\" = \"a\\tb\\u00e9\"\r\na . b = []\r\n");
    assert_eq!(document.entries[0].key, "my key");
    assert_eq!(
        document.entries[0].value,
        Value::String("a\tb\u{e9}".into())
    );
    assert_eq!(document.entries[1].key, "a.b");
    assert_eq!(document.entries[1].value, Value::Array(vec![]));
}

#[test]
fn names_the_values_the_files_never_take() {
    let document = ok("a = 1.5\nb = true\nc = { x = \"}\" }\nd = \"\"\"\nmany\n\"\"\"\ne = [1, [\"x\"]]\nf = 1979-05-27\n");
    let kinds: Vec<&Value> = document.entries.iter().map(|e| &e.value).collect();
    assert_eq!(kinds[0], &Value::Other("a number"));
    assert_eq!(kinds[1], &Value::Other("`true` or `false`"));
    assert_eq!(kinds[2], &Value::Other("an inline table"));
    assert_eq!(kinds[3], &Value::Other("a multi-line string"));
    let Value::Array(elements) = kinds[4] else {
        panic!("an array");
    };
    assert_eq!(elements[0].value, Value::Other("a number"));
    assert_eq!(elements[1].value, Value::Other("an array"));
    assert_eq!(kinds[5], &Value::Other("a number"));
}

#[test]
fn reads_table_headers() {
    let document = ok("[project]\nname = \"A\"\n[[more]]\n");
    let names: Vec<&str> = document.tables.iter().map(|t| t.0.as_str()).collect();
    assert_eq!(names, ["project", "more"]);
}

#[test]
fn reports_text_that_is_not_toml() {
    assert_eq!(error("name = App\n"), "`App` is not a TOML value");
    assert_eq!(
        error("name = \"App\n"),
        "a string is not closed on its line"
    );
    assert_eq!(error("name \"App\"\n"), "`name` has no `=` after it");
    assert_eq!(error("name =\n"), "a value was expected");
    assert_eq!(
        error("name = \"A\" \"B\"\n"),
        "a line has more after its value"
    );
    assert_eq!(
        error("a = [\"x\" \"y\"]\n"),
        "the elements of an array need a `,` between them"
    );
    assert_eq!(error("a = [\"x\",\n"), "an array is not closed");
    assert_eq!(
        error("a = \"\\q\"\n"),
        "a string has an escape TOML does not know"
    );
    assert_eq!(error("[project\n"), "a table header is not closed");
    assert_eq!(error("= 1\n"), "a key was expected");
    assert_eq!(error("a = { x = 1\n"), "a `{` is not closed");
    assert_eq!(error("a = '''x\n"), "a multi-line string is not closed");
}

#[test]
fn a_key_written_twice_points_at_the_second() {
    let source = "name = \"A\"\nname = \"B\"\n";
    let diagnostic = parse(source).unwrap_err();
    assert_eq!(diagnostic.message, "`name` is written twice");
    assert_eq!(diagnostic.label, "the first `name` is on line 1");
    assert_eq!(diagnostic.span.start_position(source).line, 2);
}
