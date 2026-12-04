import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";
import { bazzPath } from "./config";

export const TASK_TYPE = "bazz";
export const PROBLEM_MATCHER = "$bazz";

export type BazzCommand = "run" | "check" | "build";

export interface BazzTaskDefinition extends vscode.TaskDefinition {
  command: BazzCommand;
  program?: string;
  release?: boolean;
  args?: string[];
}

/** The folder to run in and the program to pass, if any. */
export interface Target {
  cwd: string;
  program?: string;
}

const PROJECT_EXTENSIONS = [".bazzsln", ".bazzproj"];

/** The project or solution file inside a folder; a solution wins over a project. */
function projectFileIn(folder: string): string | undefined {
  let names: string[];
  try {
    names = fs.readdirSync(folder);
  } catch {
    return undefined;
  }
  for (const extension of PROJECT_EXTENSIONS) {
    const found = names.find((name) => name.endsWith(extension));
    if (found) {
      return path.join(folder, found);
    }
  }
  return undefined;
}

/**
 * Where a command runs for a file. The nearest folder up to the workspace
 * folder that holds a .bazzproj or .bazzsln is the project: run there with
 * no program. With none, the file itself is the program.
 */
export function targetFor(file: vscode.Uri, forBuild: boolean): Target {
  const root = vscode.workspace.getWorkspaceFolder(file)?.uri.fsPath;
  let folder = path.dirname(file.fsPath);
  for (;;) {
    const project = projectFileIn(folder);
    if (project) {
      return forBuild ? { cwd: folder, program: project } : { cwd: folder };
    }
    const parent = path.dirname(folder);
    if (folder === root || parent === folder || !root || !folder.startsWith(root)) {
      break;
    }
    folder = parent;
  }
  return { cwd: path.dirname(file.fsPath), program: file.fsPath };
}

function argumentsFor(definition: BazzTaskDefinition, program: string | undefined): string[] {
  const release = definition.release ? ["--release"] : [];
  const program_ = program ? [program] : [];
  const extra = definition.args ?? [];
  switch (definition.command) {
    case "run":
      return ["run", ...release, ...program_, ...extra];
    case "build":
      return ["build", ...program_, ...release, ...extra];
    default:
      return ["check", ...release, ...program_, ...extra];
  }
}

export function makeTask(
  scope: vscode.WorkspaceFolder | vscode.TaskScope.Workspace,
  definition: BazzTaskDefinition,
  target: Target,
): vscode.Task {
  const label = definition.release ? `${definition.command} --release` : definition.command;
  const task = new vscode.Task(
    definition,
    scope,
    label,
    "bazz",
    new vscode.ProcessExecution(bazzPath(), argumentsFor(definition, target.program), { cwd: target.cwd }),
    [PROBLEM_MATCHER],
  );
  task.presentationOptions = {
    reveal: vscode.TaskRevealKind.Always,
    panel: vscode.TaskPanelKind.Shared,
    clear: true,
    focus: false,
  };
  if (definition.command === "check") {
    task.group = vscode.TaskGroup.Test;
  } else if (definition.command === "build") {
    task.group = vscode.TaskGroup.Build;
  }
  return task;
}

/** Resolves a task from tasks.json: `program` is relative to the workspace folder. */
function resolve(task: vscode.Task): vscode.Task | undefined {
  const definition = task.definition as BazzTaskDefinition;
  const scope = task.scope;
  if (typeof scope !== "object") {
    return undefined;
  }
  const cwd = scope.uri.fsPath;
  const program = definition.program ? path.resolve(cwd, definition.program) : undefined;
  return makeTask(scope, definition, { cwd, program });
}

/** One task per command for each workspace folder, listed in Terminal > Run Task. */
function provide(): vscode.Task[] {
  const tasks: vscode.Task[] = [];
  for (const folder of vscode.workspace.workspaceFolders ?? []) {
    const cwd = folder.uri.fsPath;
    const definitions: BazzTaskDefinition[] = [
      { type: TASK_TYPE, command: "run" },
      { type: TASK_TYPE, command: "check" },
      { type: TASK_TYPE, command: "build", release: true },
    ];
    for (const definition of definitions) {
      tasks.push(makeTask(folder, definition, { cwd }));
    }
  }
  return tasks;
}

export function registerTaskProvider(): vscode.Disposable {
  return vscode.tasks.registerTaskProvider(TASK_TYPE, {
    provideTasks: provide,
    resolveTask: resolve,
  });
}
