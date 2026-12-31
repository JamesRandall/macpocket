// Connects VS Code's debugger to MacPocket: macpocket-mcp, inside the app,
// is the debug adapter. With --attach it opens the app, and debugs the console
// in its window.

const vscode = require("vscode");
const { execFile } = require("child_process");
const fs = require("fs");
const path = require("path");

const bundleID = "com.accidentalfish.macpocket";

function findServer() {
  const set = vscode.workspace.getConfiguration("macpocket").get("server");
  if (set) return Promise.resolve(set);
  if (process.platform === "linux") {
    const places = [path.join(process.env.HOME || "", ".local/bin"), ...(process.env.PATH || "").split(path.delimiter), "/usr/bin"];
    const found = places.map((p) => path.join(p, "macpocket-mcp")).find((p) => fs.existsSync(p));
    return found ? Promise.resolve(found) : Promise.reject(new Error("MacPocket isn't installed. Install it, or set the server setting to where macpocket-mcp is."));
  }
  return new Promise((resolve, reject) => {
    execFile("mdfind", [`kMDItemCFBundleIdentifier == "${bundleID}"`], (error, out) => {
      const apps = ["/Applications/MacPocket.app", ...(out || "").split("\n").filter(Boolean)];
      const found = apps.map((a) => path.join(a, "Contents/MacOS/macpocket-mcp")).find((p) => fs.existsSync(p));
      if (found) resolve(found);
      else reject(new Error("MacPocket isn't installed. Put it in Applications, or set macpocket.server to where macpocket-mcp is."));
    });
  });
}

function activate(context) {
  context.subscriptions.push(
    vscode.debug.registerDebugAdapterDescriptorFactory("macpocket", {
      async createDebugAdapterDescriptor(session) {
        const hidden = session.configuration.request === "launch" && session.configuration.window === false;
        return new vscode.DebugAdapterExecutable(await findServer(), hidden ? ["--dap"] : ["--dap", "--attach"]);
      },
    }),
    vscode.debug.registerDebugConfigurationProvider("macpocket", {
      resolveDebugConfiguration(folder, config) {
        // F5 with no launch.json, on TLCS-900/H source.
        const file = vscode.window.activeTextEditor && vscode.window.activeTextEditor.document.fileName;
        if (!config.type && !config.request && file && /\.(asm|s)$/i.test(file)) {
          return { type: "macpocket", request: "launch", name: "Run on MacPocket", program: file };
        }
        return config;
      },
    })
  );
}

module.exports = { activate, deactivate() {} };
