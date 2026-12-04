// The debugger contribution in package.json: the shape VS Code reads to offer
// F5, launch.json completion and breakpoints in .bazz files. A typo here fails
// silently inside the editor, so it is checked here.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));

const debuggers = manifest.contributes.debuggers;
assert.equal(debuggers.length, 1);
const [bazz] = debuggers;
assert.equal(bazz.type, "bazz");
assert.deepEqual(bazz.languages, ["bazz"]);

const launch = bazz.configurationAttributes.launch;
assert.deepEqual(launch.required, ["program"]);
for (const attribute of ["program", "args", "cwd", "env", "stopOnEntry", "evaluateGetters"]) {
  assert.ok(launch.properties[attribute], `launch attribute ${attribute}`);
}

for (const configuration of bazz.initialConfigurations) {
  assert.equal(configuration.type, "bazz");
  assert.equal(configuration.request, "launch");
}
assert.ok(bazz.configurationSnippets.length > 0);

assert.ok(
  manifest.contributes.breakpoints.some((breakpoint) => breakpoint.language === "bazz"),
  "breakpoints can be set in .bazz files",
);
for (const event of ["onDebugResolve:bazz", "onDebugDynamicConfigurations:bazz"]) {
  assert.ok(manifest.activationEvents.includes(event), event);
}
assert.ok(manifest.categories.includes("Debuggers"));

console.log("debugger: ok");
