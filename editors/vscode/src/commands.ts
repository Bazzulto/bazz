import * as vscode from "vscode";
import { restartServer, showOutput } from "./client";
import { settings } from "./config";
import { type BazzCommand, makeTask, targetFor, TASK_TYPE } from "./tasks";

const BAZZ_LANGUAGES = ["bazz", "bazz-project"];

async function runBazz(command: BazzCommand, release: boolean): Promise<void> {
  const editor = vscode.window.activeTextEditor;
  const document = editor?.document;
  const file = document && BAZZ_LANGUAGES.includes(document.languageId) && document.uri.scheme === "file"
    ? document.uri
    : undefined;

  if (file && document?.isDirty && settings().get<boolean>("saveBeforeRun", true)) {
    await document.save();
  }

  let scope: vscode.WorkspaceFolder | vscode.TaskScope.Workspace;
  let target;
  if (file) {
    scope = vscode.workspace.getWorkspaceFolder(file) ?? vscode.TaskScope.Workspace;
    target = targetFor(file, command === "build");
  } else {
    const folder = vscode.workspace.workspaceFolders?.[0];
    if (!folder) {
      void vscode.window.showWarningMessage("Open a .bazz file or a folder first.");
      return;
    }
    scope = folder;
    target = { cwd: folder.uri.fsPath };
  }

  const task = makeTask(scope, { type: TASK_TYPE, command, release }, target);
  await vscode.tasks.executeTask(task);
}

export function registerCommands(context: vscode.ExtensionContext): void {
  context.subscriptions.push(
    vscode.commands.registerCommand("bazz.run", () => runBazz("run", false)),
    vscode.commands.registerCommand("bazz.check", () => runBazz("check", false)),
    vscode.commands.registerCommand("bazz.buildRelease", () => runBazz("build", true)),
    vscode.commands.registerCommand("bazz.restartServer", () => restartServer()),
    vscode.commands.registerCommand("bazz.showOutput", () => showOutput()),
  );
}
