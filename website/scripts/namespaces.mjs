// The namespaces of the generated API pages, by the full name that each
// namespace page carries as its title (`Bazzulto.Text.Json`). The folders
// are lowercase (`bazzulto/text/json`), so they cannot give the name.
import fs from "node:fs";
import path from "node:path";

// Every folder under `apiDir` with an `index.md`, sorted by name.
export function namespacesOf(apiDir) {
  const found = [];
  const visit = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      if (entry.isDirectory()) visit(path.join(dir, entry.name));
    }
    const index = path.join(dir, "index.md");
    if (dir === apiDir || !fs.existsSync(index)) return;
    const title = fs.readFileSync(index, "utf8").match(/^title: "(.+)"$/m);
    if (!title) throw new Error(`${index} has no title to name its namespace`);
    found.push({ name: title[1], dir });
  };
  visit(apiDir);
  return found.sort((a, b) => a.name.localeCompare(b.name));
}
