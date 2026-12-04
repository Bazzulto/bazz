// Feeds compiler output through the two problem matcher patterns read from
// package.json, the way VS Code does: a line that matches the first pattern
// must be followed by one that matches the second.
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import assert from "node:assert/strict";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repo = resolve(root, "../..");
const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const [headPattern, locationPattern] = manifest.contributes.problemMatchers.find((m) => m.name === "bazz").pattern;
const head = new RegExp(headPattern.regexp);
const location = new RegExp(locationPattern.regexp);

function parse(output) {
  const lines = output.split("\n");
  const found = [];
  for (let i = 0; i + 1 < lines.length; i += 1) {
    const first = head.exec(lines[i]);
    const second = first && location.exec(lines[i + 1]);
    if (second) {
      found.push({
        severity: first[headPattern.severity],
        code: first[headPattern.code],
        message: first[headPattern.message],
        file: second[locationPattern.file],
        line: Number(second[locationPattern.line]),
        column: Number(second[locationPattern.column]),
      });
    }
  }
  return found;
}

const sample = `error[E0043]: a String is used where an Int is expected
 --> bad.bazz:1:14
  |
1 | var x: Int = "a"
  |              ^^^ \`"a"\` is a String
  |
  = help: give \`x\` an Int, or declare it as a String
warning[W0006]: the function \`parse_port\` does not follow the naming rule
   --> src/my dir/main.bazz:120:10
    |
120 | function parse_port() {}
`;
assert.deepEqual(parse(sample), [
  { severity: "error", code: "E0043", message: "a String is used where an Int is expected", file: "bad.bazz", line: 1, column: 14 },
  { severity: "warning", code: "W0006", message: "the function `parse_port` does not follow the naming rule", file: "src/my dir/main.bazz", line: 120, column: 10 },
]);
console.log("ok   hard-coded sample");

const bazz = [process.env.BAZZ, join(repo, "target/debug/bazz"), join(repo, "target/release/bazz")]
  .filter(Boolean)
  .find((candidate) => existsSync(candidate));
if (bazz) {
  const directory = mkdtempSync(join(tmpdir(), "bazz-matcher-"));
  try {
    const file = join(directory, "bad.bazz");
    writeFileSync(file, 'var x: Int = "a"\nvar parse_it = 1\n');
    const run = spawnSync(bazz, ["check", "bad.bazz"], { cwd: directory, encoding: "utf8" });
    const found = parse(`${run.stdout}${run.stderr}`);
    assert.ok(found.some((p) => p.code === "E0043" && p.file === "bad.bazz" && p.line === 1 && p.column === 14), run.stderr);
    assert.ok(found.length >= 1);
    console.log(`ok   real output of ${bazz}`);
  } finally {
    rmSync(directory, { recursive: true, force: true });
  }
} else {
  console.log("skip real compiler output: no bazz binary found (set BAZZ or run `cargo build -p bazz-cli`)");
}
