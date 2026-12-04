import * as vscode from "vscode";
import { LanguageClient, type LanguageClientOptions, type ServerOptions } from "vscode-languageclient/node";
import { bazzPath, findExecutable, settings } from "./config";

const DOCS_URL = "https://bazzulto.github.io/bazz/";

let client: LanguageClient | undefined;
const output = vscode.window.createOutputChannel("Bazz Language Server");

export function showOutput(): void {
  output.show(true);
}

export async function startServer(): Promise<void> {
  if (client || !settings().get<boolean>("lsp.enable", true)) {
    return;
  }
  const command = bazzPath();
  const executable = findExecutable(command);
  if (!executable) {
    void reportMissing(command);
    return;
  }

  const serverOptions: ServerOptions = { command: executable, args: ["lsp"] };
  const clientOptions: LanguageClientOptions = {
    documentSelector: [
      { language: "bazz", scheme: "file" },
      { language: "bazz", scheme: "untitled" },
    ],
    synchronize: {
      fileEvents: vscode.workspace.createFileSystemWatcher("**/*.{bazz,bazzproj,bazzsln}"),
    },
    outputChannel: output,
  };

  const started = new LanguageClient("bazz", "Bazz Language Server", serverOptions, clientOptions);
  client = started;
  try {
    await started.start();
  } catch (error) {
    client = undefined;
    output.appendLine(`The language server did not start: ${String(error)}`);
    void vscode.window
      .showErrorMessage(
        "The Bazz language server did not start. See the Bazz Language Server output for details.",
        "Show Output",
      )
      .then((choice) => (choice ? showOutput() : undefined));
  }
}

export async function stopServer(): Promise<void> {
  const running = client;
  client = undefined;
  if (running) {
    await running.stop().catch(() => undefined);
  }
}

export async function restartServer(): Promise<void> {
  await stopServer();
  await startServer();
}

async function reportMissing(command: string): Promise<void> {
  output.appendLine(`Cannot find the bazz executable "${command}".`);
  const choice = await vscode.window.showErrorMessage(
    `Bazz: cannot find the "${command}" executable, so the language server is off. Install Bazz or set "bazz.path".`,
    "Open Settings",
    "Open Docs",
  );
  if (choice === "Open Settings") {
    await vscode.commands.executeCommand("workbench.action.openSettings", "bazz.path");
  } else if (choice === "Open Docs") {
    await vscode.env.openExternal(vscode.Uri.parse(DOCS_URL));
  }
}
