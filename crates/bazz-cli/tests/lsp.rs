//! `bazz lsp`, driven over standard input and output with JSON-RPC, as an
//! editor drives it. One test per feature, and one for a client with
//! fewer capabilities (no snippets, plain text only).

use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

struct Client {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next_id: u64,
    /// The last diagnostics published for each file, by URI.
    diagnostics: HashMap<String, Value>,
}

fn uri(path: &Path) -> String {
    format!("file://{}", fs::canonicalize(path).unwrap().display())
}

/// A client like VS Code: Markdown, snippets, nested symbols.
fn rich() -> Value {
    json!({
        "general": { "positionEncodings": ["utf-16"] },
        "textDocument": {
            "hover": { "contentFormat": ["markdown", "plaintext"] },
            "completion": { "completionItem": {
                "snippetSupport": true,
                "documentationFormat": ["markdown", "plaintext"]
            } },
            "signatureHelp": { "signatureInformation": { "documentationFormat": ["markdown"] } },
            "documentSymbol": { "hierarchicalDocumentSymbolSupport": true }
        }
    })
}

/// A client with the least: plain text, no snippets, a flat symbol list,
/// and a preference for UTF-8 columns.
fn plain() -> Value {
    json!({
        "general": { "positionEncodings": ["utf-8", "utf-16"] },
        "textDocument": {
            "hover": { "contentFormat": ["plaintext"] },
            "completion": { "completionItem": { "documentationFormat": ["plaintext"] } }
        }
    })
}

impl Client {
    fn start(capabilities: Value) -> (Client, Value) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_bazz"))
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("bazz lsp starts");
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut client = Client {
            child,
            input,
            output,
            next_id: 1,
            diagnostics: HashMap::new(),
        };
        let result = client.request(
            "initialize",
            json!({ "processId": null, "rootUri": null, "capabilities": capabilities }),
        );
        client.notify("initialized", json!({}));
        (client, result)
    }

    fn send(&mut self, message: Value) {
        let body = message.to_string();
        write!(self.input, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        self.input.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut length = 0;
        loop {
            let mut line = String::new();
            self.output
                .read_line(&mut line)
                .expect("the server answers");
            let line = line.trim();
            if line.is_empty() {
                break;
            }
            if let Some(value) = line.strip_prefix("Content-Length: ") {
                length = value.parse().unwrap();
            }
        }
        let mut body = vec![0; length];
        self.output.read_exact(&mut body).unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Sends a request and waits for its answer, noting diagnostics that
    /// arrive before it.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let message = self.read();
            if message["method"] == "textDocument/publishDiagnostics" {
                let params = &message["params"];
                self.diagnostics.insert(
                    params["uri"].as_str().unwrap().into(),
                    params["diagnostics"].clone(),
                );
            } else if message["id"] == json!(id) {
                assert!(message.get("error").is_none(), "{message}");
                return message["result"].clone();
            }
        }
    }

    fn open(&mut self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "bazz", "version": 1, "text": text } }),
        );
    }

    fn change(&mut self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didChange",
            json!({ "textDocument": { "uri": uri, "version": 2 }, "contentChanges": [{ "text": text }] }),
        );
    }

    /// Diagnostics are sent when the server is idle; a request after the
    /// notification makes sure they arrived.
    fn diagnostics_of(&mut self, uri: &str) -> Value {
        self.request(
            "textDocument/documentSymbol",
            json!({ "textDocument": { "uri": uri } }),
        );
        self.diagnostics.get(uri).cloned().unwrap_or(Value::Null)
    }

    fn at(&mut self, method: &str, uri: &str, line: u32, character: u32) -> Value {
        self.request(
            method,
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character }
            }),
        )
    }

    fn finish(mut self) {
        self.request("shutdown", Value::Null);
        self.notify("exit", Value::Null);
        assert!(self.child.wait().unwrap().success());
    }
}

/// A scratch folder with one `main.bazz`, returning its URI.
fn script(name: &str, text: &str) -> (PathBuf, String) {
    let folder = std::env::temp_dir()
        .join("bazz-lsp-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join("main.bazz");
    fs::write(&file, text).unwrap();
    let uri = uri(&file);
    (folder, uri)
}

fn labels(items: &Value) -> Vec<String> {
    let list = items
        .as_array()
        .unwrap_or_else(|| items["items"].as_array().unwrap());
    list.iter()
        .map(|item| item["label"].as_str().unwrap().to_string())
        .collect()
}

const SHAPES: &str = "\
/// A circle of a given radius.
class Circle {
  public radius: Float

  public new(radius: Float) {
    this.radius = radius
  }

  /// The area of the circle.
  ///
  /// - Returns: pi times the radius squared
  public function Area() Float {
    return 3.14159 * radius * radius
  }
}

/// Adds two numbers.
///
/// - Parameter a: the first number
function Add(a: Int, b: Int) Int {
  return a + b
}

var total = Add(1, 2)
var circle = new Circle(2.0)
Console.WriteLine(total)
Console.WriteLine(circle.Area())
Console.WriteLine(\"héllo\".Upper())
";

fn line_of(text: &str, needle: &str) -> (u32, u32) {
    let at = text
        .find(needle)
        .unwrap_or_else(|| panic!("`{needle}` is in the text"));
    let line = text[..at].matches('\n').count() as u32;
    let column = text[..at].rsplit('\n').next().unwrap().chars().count() as u32;
    (line, column)
}

#[test]
fn initialize_announces_the_features() {
    let (client, result) = Client::start(rich());
    let capabilities = &result["capabilities"];
    assert_eq!(capabilities["hoverProvider"], true);
    assert_eq!(capabilities["definitionProvider"], true);
    assert_eq!(capabilities["documentSymbolProvider"], true);
    assert_eq!(
        capabilities["completionProvider"]["triggerCharacters"],
        json!(["."])
    );
    assert_eq!(
        capabilities["signatureHelpProvider"]["triggerCharacters"],
        json!(["(", ","])
    );
    assert_eq!(capabilities["positionEncoding"], "utf-16");
    assert_eq!(result["serverInfo"]["name"], "bazz");
    client.finish();
}

#[test]
fn diagnostics_follow_open_change_and_save() {
    let (_, doc) = script("diagnostics", "");
    let (mut client, _) = Client::start(rich());
    client.open(&doc, "var total = 1\nConsole.WriteLine(totl)\n");
    let found = client.diagnostics_of(&doc);
    let first = &found[0];
    assert_eq!(first["code"], "E0010");
    assert_eq!(first["source"], "bazz");
    assert_eq!(first["severity"], 1);
    assert_eq!(
        first["range"]["start"],
        json!({ "line": 1, "character": 18 })
    );
    assert_eq!(first["range"]["end"], json!({ "line": 1, "character": 22 }));
    assert!(first["message"]
        .as_str()
        .unwrap()
        .contains("`totl` is not defined"));
    assert!(first["message"]
        .as_str()
        .unwrap()
        .contains("help: check the spelling"));
    assert!(first["relatedInformation"][0]["message"]
        .as_str()
        .unwrap()
        .contains("no variable"));
    // Fixing the text clears them, before anything is saved.
    client.change(&doc, "var total = 1\nConsole.WriteLine(total)\n");
    assert_eq!(client.diagnostics_of(&doc), json!([]));
    client.change(&doc, "var total = 1\nConsole.WriteLine(tota)\n");
    client.notify(
        "textDocument/didSave",
        json!({ "textDocument": { "uri": doc } }),
    );
    assert_eq!(client.diagnostics_of(&doc)[0]["code"], "E0010");
    client.finish();
}

#[test]
fn warnings_carry_their_code_and_severity() {
    let (_, doc) = script("warning", "");
    let (mut client, _) = Client::start(rich());
    client.open(&doc, "var Total = 1\nConsole.WriteLine(Total)\n");
    let found = client.diagnostics_of(&doc);
    assert_eq!(found[0]["severity"], 2, "{found}");
    assert!(found[0]["code"].as_str().unwrap().starts_with('W'));
    client.finish();
}

#[test]
fn hover_shows_types_declarations_and_docs() {
    let (_, doc) = script("hover", SHAPES);
    let (mut client, _) = Client::start(rich());
    client.open(&doc, SHAPES);
    // A function of the program, with its doc.
    let (line, column) = line_of(SHAPES, "Add(1, 2)");
    let hover = client.at("textDocument/hover", &doc, line, column + 1);
    let text = hover["contents"]["value"].as_str().unwrap();
    assert_eq!(hover["contents"]["kind"], "markdown");
    assert!(text.contains("function Add(a: Int, b: Int) Int"), "{text}");
    assert!(text.contains("Adds two numbers."), "{text}");
    assert!(text.contains("`a`: the first number"), "{text}");
    // A variable: its inferred type.
    let (line, column) = line_of(SHAPES, "WriteLine(total)");
    let hover = client.at("textDocument/hover", &doc, line, column + 12);
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("var total: Int"));
    // A method of a class of the program.
    let (line, column) = line_of(SHAPES, "circle.Area");
    let hover = client.at("textDocument/hover", &doc, line, column + 8);
    let text = hover["contents"]["value"].as_str().unwrap();
    assert!(text.contains("function Area() Float"), "{text}");
    assert!(text.contains("The area of the circle."), "{text}");
    // A member of the library, with the doc of library/Bazzulto/String.bazz;
    // the line has an accented character before it, so the column counts
    // UTF-16 units, not bytes.
    let (line, column) = line_of(SHAPES, "Upper()");
    let hover = client.at("textDocument/hover", &doc, line, column + 1);
    let text = hover["contents"]["value"].as_str().unwrap();
    assert!(text.contains("function Upper() String"), "{text}");
    assert!(text.contains("The String in capital letters."), "{text}");
    // A class of the program, with its doc.
    let hover = client.at("textDocument/hover", &doc, 1, 7);
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("class Circle"));
    client.finish();
}

#[test]
fn go_to_definition_reaches_the_program_and_the_library() {
    let (_, doc) = script("definition", SHAPES);
    let (mut client, _) = Client::start(rich());
    client.open(&doc, SHAPES);
    let (line, column) = line_of(SHAPES, "Add(1, 2)");
    let found = client.at("textDocument/definition", &doc, line, column + 1);
    assert_eq!(found[0]["uri"], doc);
    let (declared, _) = line_of(SHAPES, "function Add");
    assert_eq!(found[0]["range"]["start"]["line"], declared);
    // `new Circle`: the class.
    let (line, column) = line_of(SHAPES, "new Circle(2.0)");
    let found = client.at("textDocument/definition", &doc, line, column + 6);
    assert_eq!(found[0]["range"]["start"]["line"], 1);
    // `Upper`: the declaration in the library, as a file that exists.
    let (line, column) = line_of(SHAPES, "Upper()");
    let found = client.at("textDocument/definition", &doc, line, column + 1);
    let target = found[0]["uri"].as_str().unwrap();
    assert!(target.ends_with("Bazzulto/String.bazz"), "{target}");
    let text = fs::read_to_string(target.strip_prefix("file://").unwrap()).unwrap();
    let at = found[0]["range"]["start"]["line"].as_u64().unwrap() as usize;
    assert!(text.lines().nth(at).unwrap().contains("function Upper()"));
    // `Console`: the class of the library.
    let (line, column) = line_of(SHAPES, "Console.WriteLine(total)");
    let found = client.at("textDocument/definition", &doc, line, column + 2);
    assert!(found[0]["uri"]
        .as_str()
        .unwrap()
        .ends_with("Bazzulto/Console.bazz"));
    client.finish();
}

#[test]
fn completion_offers_keywords_locals_members_and_namespaces() {
    let (_, doc) = script("completion", "");
    let (mut client, _) = Client::start(rich());
    // A plain name: locals and parameters in scope, declarations, keywords.
    let text = "function Add(first: Int, second: Int) Int {\n  var sum = first\n  \n}\nfunction Other() Int {\n  var hidden = 1\n  return hidden\n}\nvar later = 1\n";
    client.open(&doc, text);
    let items = client.at("textDocument/completion", &doc, 2, 2);
    let names = labels(&items);
    for expected in ["first", "second", "sum", "Add", "String", "while", "class"] {
        assert!(
            names.contains(&expected.to_string()),
            "{expected} in {names:?}"
        );
    }
    // The script's variables are visible in its functions (spec chapter 11),
    // a variable of another function is not.
    assert!(names.contains(&"later".to_string()), "{names:?}");
    assert!(!names.contains(&"hidden".to_string()), "{names:?}");
    let sum = items
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == "sum")
        .unwrap();
    assert!(sum["detail"].as_str().unwrap().contains("Int"));
    // Members after a dot, with the type inferred: a String.
    client.change(&doc, "var name = \"Ana\"\nname.\n");
    let items = client.at("textDocument/completion", &doc, 1, 5);
    let names = labels(&items);
    assert!(names.contains(&"Upper".to_string()), "{names:?}");
    assert!(names.contains(&"Length".to_string()), "{names:?}");
    assert!(names.contains(&"ToString".to_string()), "{names:?}");
    let upper = items
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == "Upper")
        .unwrap();
    assert!(upper["documentation"]["value"]
        .as_str()
        .unwrap()
        .contains("capital letters"));
    assert_eq!(
        upper["insertTextFormat"], 2,
        "snippets are on for this client"
    );
    // Members of a class of the program, after a prefix.
    client.change(&doc, &format!("{SHAPES}circle.A\n"));
    let (line, _) = line_of(&format!("{SHAPES}circle.A\n"), "circle.A\n");
    let names = labels(&client.at("textDocument/completion", &doc, line, 8));
    assert!(
        names.contains(&"Area".to_string()) && names.contains(&"radius".to_string()),
        "{names:?}"
    );
    // A list: members of the library's List, found by the inferred type.
    client.change(&doc, "var numbers = [1, 2, 3]\nnumbers.\n");
    let names = labels(&client.at("textDocument/completion", &doc, 1, 8));
    assert!(names.contains(&"Map".to_string()), "{names:?}");
    // Static members after a type name.
    client.change(&doc, "Int.\n");
    let names = labels(&client.at("textDocument/completion", &doc, 0, 4));
    assert!(names.contains(&"Parse".to_string()), "{names:?}");
    // Namespaces after `import`.
    client.change(&doc, "import Bazzulto.\n");
    let names = labels(&client.at("textDocument/completion", &doc, 0, 16));
    assert!(names.contains(&"Collections".to_string()), "{names:?}");
    client.change(&doc, "import \n");
    let names = labels(&client.at("textDocument/completion", &doc, 0, 7));
    assert!(names.contains(&"Bazzulto".to_string()), "{names:?}");
    client.finish();
}

#[test]
fn document_symbols_outline_the_file() {
    let (_, doc) = script("symbols", SHAPES);
    let (mut client, _) = Client::start(rich());
    client.open(&doc, SHAPES);
    let symbols = client.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": doc } }),
    );
    let names: Vec<&str> = symbols
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Circle", "Add", "total", "circle"]);
    let circle = &symbols[0];
    assert_eq!(circle["kind"], 5);
    let members: Vec<&str> = circle["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(members, ["radius", "new", "Area"]);
    assert_eq!(symbols[1]["kind"], 12);
    client.finish();
}

#[test]
fn signature_help_marks_the_current_parameter() {
    let (_, doc) = script("signature", SHAPES);
    let (mut client, _) = Client::start(rich());
    client.open(&doc, SHAPES);
    let (line, column) = line_of(SHAPES, "Add(1, 2)");
    let first = client.at("textDocument/signatureHelp", &doc, line, column + 4);
    assert_eq!(
        first["signatures"][0]["label"],
        "function Add(a: Int, b: Int) Int"
    );
    assert_eq!(first["activeParameter"], 0);
    assert_eq!(first["signatures"][0]["parameters"][1]["label"], "b: Int");
    let second = client.at("textDocument/signatureHelp", &doc, line, column + 7);
    assert_eq!(second["activeParameter"], 1);
    // A constructor, and a method of the library.
    let (line, column) = line_of(SHAPES, "new Circle(2.0)");
    let help = client.at("textDocument/signatureHelp", &doc, line, column + 12);
    assert!(help["signatures"][0]["label"]
        .as_str()
        .unwrap()
        .contains("new(radius: Float)"));
    client.change(&doc, "var text = \"a,b\"\nvar parts = text.Split(\",\")\n");
    let help = client.at("textDocument/signatureHelp", &doc, 1, 24);
    assert!(
        help["signatures"][0]["label"]
            .as_str()
            .unwrap()
            .contains("Split("),
        "{help}"
    );
    // Outside a call there is none.
    assert!(client
        .at("textDocument/signatureHelp", &doc, 0, 3)
        .is_null());
    client.finish();
}

#[test]
fn a_project_is_checked_as_bazz_check_does() {
    let folder = std::env::temp_dir()
        .join("bazz-lsp-tests")
        .join(format!("project-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join("Geometry")).unwrap();
    fs::write(
        folder.join("App.bazzproj"),
        "name = \"App\"\nversion = \"1.0.0\"\nkind = \"exe\"\n",
    )
    .unwrap();
    let math = "namespace Geometry\n\n/// Doubles a number.\npublic function Double(value: Int) Int {\n  return value * 2\n}\n";
    fs::write(folder.join("Geometry/Math.bazz"), math).unwrap();
    let main = "import Geometry\n\nConsole.WriteLine(Double(21))\n";
    fs::write(folder.join("main.bazz"), main).unwrap();
    let main_uri = uri(&folder.join("main.bazz"));
    let math_uri = uri(&folder.join("Geometry/Math.bazz"));
    let (mut client, _) = Client::start(rich());
    client.open(&main_uri, main);
    assert_eq!(client.diagnostics_of(&main_uri), json!([]));
    // Hover and definition cross the file boundary.
    let hover = client.at("textDocument/hover", &main_uri, 2, 20);
    assert!(hover["contents"]["value"]
        .as_str()
        .unwrap()
        .contains("Doubles a number."));
    let found = client.at("textDocument/definition", &main_uri, 2, 20);
    assert_eq!(found[0]["uri"], math_uri);
    // An unsaved change of the other file is seen by this one.
    client.open(&math_uri, math);
    client.change(&math_uri, &math.replace("Double", "Twice"));
    let found = client.diagnostics_of(&main_uri);
    assert!(
        found
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E0010"),
        "{found}"
    );
    client.finish();
}

#[test]
fn a_client_without_markdown_or_snippets_gets_plain_text() {
    let (_, doc) = script("plain", SHAPES);
    let (mut client, result) = Client::start(plain());
    assert_eq!(result["capabilities"]["positionEncoding"], "utf-8");
    client.open(&doc, SHAPES);
    // Columns are bytes now: the `é` before `.Upper` takes two.
    let (line, column) = line_of(SHAPES, "Upper()");
    let hover = client.at("textDocument/hover", &doc, line, column + 2);
    assert_eq!(hover["contents"]["kind"], "plaintext");
    let text = hover["contents"]["value"].as_str().unwrap();
    assert!(text.starts_with("public function Upper() String"), "{text}");
    assert!(!text.contains("```") && !text.contains("**"), "{text}");
    // Completion: no snippet format, plain documentation.
    client.change(&doc, "var name = \"Ana\"\nname.\n");
    let items = client.at("textDocument/completion", &doc, 1, 5);
    let upper = items
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["label"] == "Upper")
        .unwrap();
    assert!(upper.get("insertTextFormat").is_none(), "{upper}");
    assert!(upper.get("insertText").is_none(), "{upper}");
    assert_eq!(upper["documentation"]["kind"], "plaintext");
    // Symbols come flat, with their containers.
    client.change(&doc, SHAPES);
    let symbols = client.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": doc } }),
    );
    let area = symbols
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Area")
        .unwrap();
    assert_eq!(area["containerName"], "Circle");
    assert!(area["location"]["uri"] == doc);
    client.finish();
}

#[test]
fn unknown_requests_get_an_error_and_the_server_goes_on() {
    let (mut client, _) = Client::start(rich());
    client
        .send(json!({ "jsonrpc": "2.0", "id": 99, "method": "textDocument/rename", "params": {} }));
    let answer = client.read();
    assert_eq!(answer["error"]["code"], -32601);
    client.finish();
}
