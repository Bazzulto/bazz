import * as vscode from "vscode";
import { bazzPath, findExecutable } from "./config";

// The debugger is `bazz debug`, a Debug Adapter Protocol server on stdio
// (docs/09-debugger.md). VS Code starts it as an executable adapter: the
// extension only says which program to run and fills in a launch
// configuration when the folder has no launch.json.

const TYPE = "bazz";

class AdapterFactory implements vscode.DebugAdapterDescriptorFactory {
  createDebugAdapterDescriptor(): vscode.ProviderResult<vscode.DebugAdapterDescriptor> {
    const command = bazzPath();
    if (!findExecutable(command)) {
      void vscode.window.showErrorMessage(
        `Bazz: cannot debug, \`${command}\` was not found. Set bazz.path or put bazz on your PATH.`,
      );
      return undefined;
    }
    return new vscode.DebugAdapterExecutable(command, ["debug"]);
  }
}

class ConfigurationProvider implements vscode.DebugConfigurationProvider {
  // F5 with no launch.json arrives here with an empty configuration: debug
  // the project of the workspace folder, or the open file when there is none.
  resolveDebugConfiguration(
    folder: vscode.WorkspaceFolder | undefined,
    config: vscode.DebugConfiguration,
  ): vscode.ProviderResult<vscode.DebugConfiguration> {
    if (!config.type && !config.request && !config.name) {
      const editor = vscode.window.activeTextEditor;
      config.type = TYPE;
      config.request = "launch";
      config.name = "Debug Bazz program";
      config.program = folder ? "${workspaceFolder}" : editor?.document.uri.fsPath;
      config.cwd = folder ? "${workspaceFolder}" : undefined;
    }
    if (!config.program) {
      void vscode.window.showErrorMessage("Bazz: set `program` in the launch configuration.");
      return undefined;
    }
    return config;
  }
}

export function registerDebugger(): vscode.Disposable {
  return vscode.Disposable.from(
    vscode.debug.registerDebugAdapterDescriptorFactory(TYPE, new AdapterFactory()),
    vscode.debug.registerDebugConfigurationProvider(TYPE, new ConfigurationProvider()),
  );
}
