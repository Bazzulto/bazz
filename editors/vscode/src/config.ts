import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";

const SECTION = "bazz";

export function settings(): vscode.WorkspaceConfiguration {
  return vscode.workspace.getConfiguration(SECTION);
}

/** True when a change touches one of the settings the extension reads. */
export function affects(event: vscode.ConfigurationChangeEvent, key: string): boolean {
  return event.affectsConfiguration(`${SECTION}.${key}`);
}

/** The value of `bazz.path` with `~` and `${workspaceFolder}` expanded. */
export function bazzPath(): string {
  let value = settings().get<string>("path", "bazz").trim() || "bazz";
  const folder = vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "";
  value = value.replaceAll("${workspaceFolder}", folder);
  if (value === "~" || value.startsWith("~/") || value.startsWith("~\\")) {
    value = path.join(os.homedir(), value.slice(1));
  }
  return value;
}

/** The absolute path of the executable, or undefined when it is not there. */
export function findExecutable(command: string): string | undefined {
  const names =
    process.platform === "win32" ? [command, `${command}.exe`, `${command}.cmd`] : [command];
  const candidates = command.includes("/") || command.includes("\\")
    ? names
    : (process.env.PATH ?? "")
        .split(path.delimiter)
        .filter(Boolean)
        .flatMap((directory) => names.map((name) => path.join(directory, name)));
  return candidates.find((candidate) => {
    try {
      return fs.statSync(candidate).isFile();
    } catch {
      return false;
    }
  });
}
