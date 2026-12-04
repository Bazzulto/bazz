//! The JSON the adapter reads and writes.

use super::*;

#[test]
fn reads_and_writes_what_a_client_sends() {
    let text = r#"{"seq":1,"type":"request","arguments":{"linesStartAt1":false,"x":[1,2.5,null,"a\n\u00e9\ud83d\ude00"]}}"#;
    let value = Json::parse(text).expect("valid");
    assert_eq!(value.get("seq").as_i64(), Some(1));
    let items = value.get("arguments").get("x").items();
    assert_eq!(items[1], Json::Number(2.5));
    assert_eq!(items[3].as_str(), Some("a\né😀"));
    assert_eq!(Json::parse(&value.to_string()), Ok(value));
}

#[test]
fn a_bad_message_is_an_error_not_a_crash() {
    for text in [
        "",
        "{",
        "[1,",
        "{\"a\" 1}",
        "tru",
        "\"x",
        "1 2",
        &"[".repeat(1000),
    ] {
        assert!(Json::parse(text).is_err(), "{text}");
    }
}
