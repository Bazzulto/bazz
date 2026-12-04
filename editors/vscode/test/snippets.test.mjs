// Expands every snippet with its placeholder defaults and runs `bazz check`
// on the result. Skips with a message when no bazz binary is found.
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "..");
const repo = resolve(root, "../..");

const candidates = [
  process.env.BAZZ,
  join(repo, "target/debug/bazz"),
  join(repo, "target/release/bazz"),
].filter(Boolean);
let bazz = candidates.find((candidate) => existsSync(candidate));
if (!bazz) {
  const onPath = spawnSync("bazz", ["--version"]);
  if (onPath.status === 0) bazz = "bazz";
}
if (!bazz) {
  console.log("snippets: no bazz binary found (set BAZZ or run `cargo build -p bazz-cli`); skipped");
  process.exit(0);
}

// Names the snippets use but do not declare: a snippet is a fragment.
const preamble = "var value = 1\nvar items = [1, 2, 3]\nvar condition = true\n";

/** Replaces ${n:default}, ${n|a,b|} and $n with the first default of n; drops $0. */
function expand(body) {
  const defaults = new Map();
  const withDefaults = body.replace(/\$\{(\d+)(?::([^}]*)|\|([^|]*)\|)?\}/g, (_, index, text, choices) => {
    const value = text ?? choices?.split(",")[0] ?? "";
    if (!defaults.has(index) || (defaults.get(index) === "" && value !== "")) defaults.set(index, value);
    return `@@${index}@@`;
  });
  return withDefaults
    .replace(/\$(\d+)/g, (_, index) => `@@${index}@@`)
    .replace(/@@(\d+)@@/g, (_, index) => (index === "0" ? "" : (defaults.get(index) ?? "")));
}

const snippets = JSON.parse(readFileSync(join(root, "snippets/bazz.code-snippets"), "utf8"));
const directory = mkdtempSync(join(tmpdir(), "bazz-snippets-"));
let failures = 0;
try {
  for (const [name, snippet] of Object.entries(snippets)) {
    const body = Array.isArray(snippet.body) ? snippet.body.join("\n") : snippet.body;
    const imports = expand(body).split("\n").filter((line) => line.startsWith("import "));
    const code = expand(body).split("\n").filter((line) => !line.startsWith("import ")).join("\n");
    const file = join(directory, "main.bazz");
    writeFileSync(file, `${imports.join("\n")}\n${preamble}${code}\n`);
    try {
      const output = execFileSync(bazz, ["check", file], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
      console.log(`ok   ${name}${output.trim() ? `\n${output}` : ""}`);
    } catch (error) {
      failures += 1;
      console.log(`FAIL ${name}\n${error.stdout ?? ""}${error.stderr ?? ""}\n--- source ---\n${readFileSync(file, "utf8")}`);
    }
  }
} finally {
  rmSync(directory, { recursive: true, force: true });
}
process.exit(failures ? 1 : 0);
