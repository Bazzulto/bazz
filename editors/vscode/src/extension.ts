import * as vscode from "vscode";
import { startServer, stopServer, restartServer } from "./client";
import { registerCommands } from "./commands";
import { affects } from "./config";
import { registerTaskProvider } from "./tasks";

export function activate(context: vscode.ExtensionContext): void {
  registerCommands(context);
  context.subscriptions.push(
    registerTaskProvider(),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (affects(event, "path") || affects(event, "lsp.enable")) {
        void restartServer();
      }
    }),
  );
  void startServer();
}

export function deactivate(): Thenable<void> {
  return stopServer();
}
