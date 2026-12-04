# 26. JSON

```bazz
import Bazzulto.Text.Json

var text = "\{\"name\": \"Ana\", \"langs\": [\"es\", \"en\"]}"
var doc = (try JsonNode.Parse(text)).OrThrow("bad JSON")
Console.WriteLine(doc.Get("name").GetString())          // Ana
Console.WriteLine(doc.Get("langs").Get(1).GetString())  // en
Console.WriteLine(doc)                                  // {"name":"Ana","langs":["es","en"]}
```

JSON is the text format most tools use to talk to each other: a config
file, the output of `git` or `docker`, a message. This chapter covers
`Bazzulto.Text.Json`, the namespace you `import` to read a JSON text into
a tree of nodes, look inside it, build one in code, and write it back.

The shape follows .NET's `System.Text.Json.Nodes` (`JsonNode`, `JsonObject`,
`JsonArray`, `JsonValue`). There is no mapping from a JSON text to your
own classes: that needs objects whose fields are known only while the
program runs ([chapter 12](12-roadmap.md#dynamic-objects-new-dynamic-)),
which Bazz does not have yet. You read the nodes, as you would read the
fields of a `Dictionary`.

## The nodes

A JSON text holds six kinds of value. A node is one of them:

| Class | JSON | Made by |
|-------|------|---------|
| `JsonObject` | `{"a": 1}`: keys with values, in the order written | `new JsonObject()` |
| `JsonArray` | `[1, 2]`: values in a row | `new JsonArray()` |
| `JsonValue` | a string, a number, `true`, `false` or `null` | `JsonValue.FromString`, `FromInt`, `FromFloat`, `FromBool`, `Null` |

All three derive from `JsonNode`, an abstract class: you never make a bare
`JsonNode`, but a variable of that type holds any node, and `is` and
`switch` tell them apart
([chapter 5](05-statements-and-expressions.md#type-patterns)):

```bazz
import Bazzulto.Text.Json

var node: JsonNode = new JsonArray()
var what = node switch {
  JsonObject o => "an object of {o.Count} keys",
  JsonArray a => "an array of {a.Count}",
  _ => "a single value"
}
```

A node is an object of a class: two nodes are equal only when they are the
same object, as for every class
([chapter 3](03-types.md#equality)).

### JsonNode

| Member | Signature | What it does |
|--------|-----------|--------------|
| `JsonNode.Parse` | `static Parse(text: String) JsonNode throws` | reads a JSON text ([below](#reading-json)) |
| `Path` | `Path String` | where the node is, written as a program would reach it: `$`, `$.items[2].name` |
| `IsNull` | `IsNull Bool` | whether the node is the JSON `null` |
| `IsInt` | `IsInt Bool` | whether the node is a number written without a fraction or an exponent that fits an Int |
| `GetString` | `GetString() String` | the text of a string node |
| `GetInt` | `GetInt() Int` | the value of an integer node |
| `GetFloat` | `GetFloat() Float` | the value of a number node; an integer node gives its Float |
| `GetBool` | `GetBool() Bool` | the value of `true` or `false` |
| `AsObject` | `AsObject() JsonObject` | the node, as an object |
| `AsArray` | `AsArray() JsonArray` | the node, as an array |
| `Get` | `Get(key: String) JsonNode` | the value of a key of an object node |
| `Get` | `Get(index: Int) JsonNode` | the element of an array node |
| `ToString` | `ToString() String` | the compact JSON text ([below](#writing-json)) |
| `ToJson` | `ToJson(indented: Bool) String` | the JSON text, indented when `indented` is true |

`Get` is for walking down a document without a cast at each step:
`doc.Get("items").Get(2).Get("name")` is
`doc.AsObject()["items"].AsArray()[2].AsObject()["name"]`.

### JsonObject

An ordered table from String keys to nodes, shown to `for` as
`(String, JsonNode)` pairs, in the order the keys were first added, like a
`Dictionary` ([chapter 14](14-collections.md#the-order-of-the-elements)):
an `IEnumerable<(String, JsonNode)>`.

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new JsonObject()` | an empty object |
| `Count` | `Count Int` | how many keys it holds |
| indexer | `this[key: String]: JsonNode`, with `get` and `set` | reads the node of `key`, or sets it, adding the key at the end when it is new |
| `Add` | `Add(key: String, node: JsonNode)` | adds a key that is not there yet |
| `Remove` | `Remove(key: String) Bool` | removes the key; whether it was there |
| `ContainsKey` | `ContainsKey(key: String) Bool` | whether the key is there |
| `GetOrNull` | `GetOrNull(key: String) JsonNode?` | the node of the key, or `null` when it is not there |
| `Keys` | `Keys List<String>` | a new List of the keys, in order |

### JsonArray

A row of nodes, an `IEnumerable<JsonNode>`. A `for` loop goes over a copy
made when it starts.

| Member | Signature | What it does |
|--------|-----------|--------------|
| constructor | `new JsonArray()` | an empty array |
| `Count` | `Count Int` | how many elements it holds |
| indexer | `this[index: Int]: JsonNode`, with `get` and `set` | reads or replaces the element at `index` |
| `Add` | `Add(node: JsonNode)` | adds a node at the end |
| `RemoveAt` | `RemoveAt(index: Int)` | removes the element at `index` |

### JsonValue

A string, a number, a Bool or `null`. It has no members of its own: read it
with the getters of `JsonNode`.

| Member | Signature | What it does |
|--------|-----------|--------------|
| `JsonValue.FromString` | `static FromString(text: String) JsonValue` | a string node |
| `JsonValue.FromInt` | `static FromInt(number: Int) JsonValue` | an integer node |
| `JsonValue.FromFloat` | `static FromFloat(number: Float) JsonValue` | a number node; throws an `ArgumentError` for `NaN` and the infinities, which JSON cannot write |
| `JsonValue.FromBool` | `static FromBool(flag: Bool) JsonValue` | `true` or `false` |
| `JsonValue.Null` | `static Null JsonValue` | a new `null` node |

### Where a node is

Each node knows the node that holds it, its **parent**, which the parser
sets and `Add` and the indexers set. `Path` follows the parents up to the
root and writes the way down: `$` for the root, `.key` for a key that is
a plain name (letters, digits and `_`, not starting with a digit),
`["any key"]` for any other key, shown as inside a List, and `[2]` for
an element. A node you made and did not add anywhere has the path `$`.
Why a parent and not a stored path? Moving or removing an element would
leave stored paths wrong, while the parent is always where the node is now.

A node is in one place: adding a node that another object or array holds
moves its parent to the new holder, and its `Path` is the new one; the old
holder still lists it. A node cannot hold itself, directly or through
other nodes: such an `Add` or indexer `set` throws an `ArgumentError`, so
writing a tree always ends.

## Reading JSON

`JsonNode.Parse(text)` reads **strict JSON**, as RFC 8259 defines it:

- the whole text is one value, with optional blanks (space, tab, `\n`,
  `\r`) around it and between its parts;
- no comments, no trailing commas, no single quotes, no keys without
  quotes, no `NaN`;
- a number is an optional `-`, digits with no leading zero (`0` alone is
  fine, `01` is not), an optional fraction `.5` and an optional exponent
  `e5`, `E-5`;
- a string holds any character except `"`, `\` and the characters below
  `U+0020`, which must be written as an escape; the escapes are `\"`,
  `\\`, `\/`, `\b`, `\f`, `\n`, `\r`, `\t` and `\uXXXX` with four hex
  digits, where a pair of `😀` is one character, and a lone
  surrogate is an error.

The text is already a String, so it is UTF-8 by the rules of
[chapter 3](03-types.md#strings-are-immutable); a file is read with `File.ReadAllText`.

A number without a fraction and without an exponent that fits an Int is an
integer node (`IsInt` is true); any other number is a Float node. `-0`
is the integer `0`, `1.0` and `1e2` are Floats, and a number too large
for an Int, such as `12345678901234567890`, is a Float. A number whose
Float is infinite, such as `1e999`, is an error.

An object that repeats a key is an error, not a silent choice of one of
them: two programs that pick different values for the same text would
disagree about what it says.

An array or an object inside another counts as one more level, and the
parser accepts at most **512** levels. Why a limit? A text of a million
`[` would otherwise ask the program for a million levels of memory, and a
program that reads JSON from outside should not be stopped by one line of
input. The parser itself keeps no recursion, so the limit is a rule about
the text, not about the machine.

### What can fail in Parse

`Parse` is marked `throws`: its text comes from outside the program. It
throws a `FormatError`, whose message is the reason, `at line` and `column`
of the character where the mistake is: lines and columns count from 1, in
characters, and only `\n` starts a new line. At the end of the text, the
position is the one after the last character.

```text
expected a `,` or `]`, found `}` at line 2, column 7
```

| Reason | The mistake |
|--------|-------------|
| `the text is empty` | no value at all, or only blanks |
| `expected <what>, found <c>` | a character that cannot be here; `<what>` is one of the list below, and `<c>` is the character in backticks, or `the end of the text` |
| `the string is not closed` | the text ends inside a string; the position is the end |
| ``a `<c>` in a string must be written as an escape`` | a character below `U+0020` inside a string, `<c>` written as `\u00XX` |
| ``\<c> is not an escape`` | a `\` before a character that has no meaning after it |
| ``a \u escape needs four hex digits`` | fewer than four, or a character that is not a hex digit |
| ``the surrogate \<xxxx> needs a low surrogate after it`` | `\uD800` to `\uDBFF` not followed by `\uDC00` to `\uDFFF` |
| ``the surrogate \<xxxx> has no high surrogate before it`` | a `\uDC00` to `\uDFFF` alone |
| `a number cannot have a leading zero` | `01`, `-012` |
| `the number <text> is too large` | a number whose Float is infinite |
| `the key <key> appears twice` | a repeated key, shown as inside a List; the position is the second one |
| `the nesting is deeper than 512 levels` | the 513th open `[` or `{` |
| `unexpected <c> after the value` | something other than blanks after the first value |

`<what>` is one of: `a value`, `a string key`, `a `:``, `a `,` or `]``,
`a `,` or `}``, `a digit`, `a digit after the `.``,
`a digit in the exponent`. In `\<xxxx>`, `xxxx` is the four hex digits as
written. The reasons are checked from the left, so the first mistake is the
one reported.

## Reading a node

The getters check the kind of the node and say what they found. They are
mistakes in the program that looked at the document, as an index outside a
List is, so they are not marked `throws`, and a program that is not sure
of its input checks first, with `is`, `IsNull` or `IsInt`
([chapter 10](10-exceptions.md#who-must-handle-what-can-throw)).

| Member | Class | Message |
|--------|-------|---------|
| `GetString`, `GetInt`, `GetFloat`, `GetBool`, `AsObject`, `AsArray` on a node of another kind | `ConversionError` | `<path> is <kind>, not <wanted>` |
| `Get(key)` on a node that is not an object, `Get(index)` on one that is not an array | `ConversionError` | `<path> is <kind>, not an Object`, `<path> is <kind>, not an Array` |
| `Get(key)` and the indexer of an object, with a key that is not there | `KeyNotFoundError` | `the key <key> is not in the JsonObject at <path>` |
| `Get(index)`, the indexer and `RemoveAt` of an array, with an index outside it | `IndexError` | `index <i> is outside the JsonArray at <path>, whose length is <n>` |
| `Add` of an object, with a key that is there | `ArgumentError` | `the key <key> is already in the JsonObject at <path>` |
| `Add` or `set` of a node into itself or into a node it holds | `ArgumentError` | `a JsonNode cannot hold itself` |
| `JsonValue.FromFloat` of `NaN` or an infinity | `ArgumentError` | `NaN and the infinities cannot be written in JSON` |

`<kind>` is `null`, `a Bool`, `an Int`, `a Float`, `a String`, `an Object` or
`an Array`; `<wanted>` is `a String`, `an Int`, `a Float`, `a Bool`, `an Object`
or `an Array`; `GetFloat` accepts an integer node, so its message appears
for the other kinds only. `<key>` is shown with its quotes, as inside a
List. `<path>` is the `Path` of the node the call is on.

## Writing JSON

```bazz
import Bazzulto.Text.Json

var user = new JsonObject()
user.Add("name", JsonValue.FromString("Ana"))
user.Add("age", JsonValue.FromInt(31))
Console.WriteLine(user.ToJson(true))
// {
//   "name": "Ana",
//   "age": 31
// }
```

`ToString()` writes the **compact** form: no blanks at all. `ToJson(true)`
writes the **indented** form: each element of an array and each key of an
object on its own line, two spaces more for each level, `": "` between a
key and its value, lines ended with `\n`, and no line break after the last
line. An empty object is `{}` and an empty array is `[]` in both forms.
`ToJson(false)` is `ToString()`.

- Strings are written in quotes. `"` and `\` get a `\`, and the control
  characters `\b`, `\f`, `\n`, `\r` and `\t` are written so; any other
  character below `U+0020` is `\u00XX` with lower case hex digits. `/` is not
  escaped and every other character, `é` or `😀`, is written as it is, in
  UTF-8.
- An integer is its digits. A Float is the shortest text that reads back as
  the same Float, and a Float with no fraction keeps one digit after the
  `.`, `7.0`, so that `Parse` of what you wrote has the same kind of
  node.
- `null`, `true` and `false` are written in lower case.

Writing never fails: the one Float JSON cannot write, `NaN` and the
infinities, cannot be put in a node. Writing goes level by level with no
recursion, so a tree as deep as you built it can be written.

`JsonNode.Parse(node.ToString())` is a tree with the same shape, kinds and
values as `node`.
