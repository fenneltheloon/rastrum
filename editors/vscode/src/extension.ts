// The Rastrum extension: starts `rastrum lsp`, and adds the preview, export
// and profile buttons. Everything that knows about music is in the language
// server; this file is only the VS Code side of it.

import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import {
  ExecuteCommandRequest,
  LanguageClient,
  LanguageClientOptions,
  ServerOptions,
} from "vscode-languageclient/node";

let client: LanguageClient | undefined;
let status: vscode.StatusBarItem | undefined;
let panel: vscode.WebviewPanel | undefined;
let previewUrl: string | undefined;

function settings() {
  const c = vscode.workspace.getConfiguration("rastrum");
  return {
    inlayHints: {
      barNumbers: c.get<string>("inlayHints.barNumbers", "every"),
      barPrefix: c.get<string>("inlayHints.barPrefix", "m."),
      pitches: c.get<boolean>("inlayHints.pitches", false),
      durations: c.get<boolean>("inlayHints.durations", false),
    },
    preview: {
      followCursor: c.get<boolean>("preview.followCursor", true),
      syncScroll: c.get<boolean>("preview.syncScroll", false),
      openBrowser: false,
      port: 0,
    },
    compileArgs: c.get<string[]>("compileArgs", []),
    updateOn: c.get<string>("updateOn", "type"),
    debounce: c.get<number>("debounce", 200),
  };
}

function isExecutable(file: string): boolean {
  try {
    fs.accessSync(file, fs.constants.X_OK);
    return fs.statSync(file).isFile();
  } catch {
    return false;
  }
}

// The `rastrum` to run. A bare name is looked up on PATH, then where
// `cargo install` puts it: VS Code started from a desktop launcher often has
// a PATH without ~/.cargo/bin, and may not have the login shell's PATH yet
// when the extension starts.
function serverCommand(): string {
  const setting = vscode.workspace.getConfiguration("rastrum").get<string>("serverPath", "rastrum").trim() || "rastrum";
  if (setting.includes("/") || setting.includes("\\")) return setting.replace(/^~(?=[\\/])/, os.homedir());
  const exts = process.platform === "win32" ? (process.env.PATHEXT ?? ".EXE").split(";").concat("") : [""];
  const dirs = (process.env.PATH ?? "").split(path.delimiter).filter(Boolean);
  const cargoHome = process.env.CARGO_HOME || path.join(os.homedir(), ".cargo");
  dirs.push(path.join(cargoHome, "bin"), path.join(os.homedir(), ".local", "bin"));
  for (const dir of dirs) {
    for (const ext of exts) {
      const file = path.join(dir, setting + ext);
      if (isExecutable(file)) return file;
    }
  }
  return setting;
}

// Whether version `a` comes before `b`, going by the numbers.
function isOlder(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => v.split(/[.+-]/).slice(0, 3).map(Number));
  const i = x.findIndex((n, i) => n !== y[i]);
  return i >= 0 && x[i] < y[i];
}

// An old `rastrum` found before the new one rejects what the new one can do,
// and its errors do not say why.
function checkVersion(context: vscode.ExtensionContext, command: string) {
  const version = client?.initializeResult?.serverInfo?.version;
  if (status) status.tooltip = `Open the Rastrum preview\nrastrum ${version ?? "(unknown version)"}: ${command}`;
  const own: string = context.extension.packageJSON.version;
  if (!version || !isOlder(version, own)) return;
  const text = `VS Code runs rastrum ${version} from ${command}, which is older than this extension (${own}). Update or delete that copy, or set rastrum.serverPath to a newer one, then run “Rastrum: Restart Language Server”.`;
  vscode.window.showWarningMessage(text, "Open settings").then((pick) => {
    if (pick) vscode.commands.executeCommand("workbench.action.openSettings", "rastrum.serverPath");
  });
}

async function startClient(context: vscode.ExtensionContext) {
  const command = serverCommand();
  const serverOptions: ServerOptions = { command, args: ["lsp"] };
  const clientOptions: LanguageClientOptions = {
    documentSelector: [{ scheme: "file", language: "rastrum" }],
    initializationOptions: settings(),
    outputChannelName: "Rastrum",
    middleware: {
      window: {
        // A click in the preview: open the source beside the preview, not
        // in the preview's own column.
        showDocument: async (params) => {
          const uri = vscode.Uri.parse(params.uri);
          const shown = vscode.window.visibleTextEditors.find((e) => e.document.uri.toString() === uri.toString());
          const column = shown?.viewColumn ?? (panel?.viewColumn === vscode.ViewColumn.One ? vscode.ViewColumn.Two : vscode.ViewColumn.One);
          const doc = await vscode.workspace.openTextDocument(uri);
          const r = params.selection;
          const editor = await vscode.window.showTextDocument(doc, { viewColumn: column, preserveFocus: !params.takeFocus });
          if (r) {
            const range = new vscode.Range(r.start.line, r.start.character, r.end.line, r.end.character);
            editor.selection = new vscode.Selection(range.start, range.end);
            editor.revealRange(range, vscode.TextEditorRevealType.InCenterIfOutsideViewport);
          }
          return { success: true };
        },
      },
    },
  };
  client = new LanguageClient("rastrum", "Rastrum", serverOptions, clientOptions);
  // The server lists its commands (rastrum.preview, …) for every editor; the
  // client would register them as VS Code commands, which clashes with this
  // extension's own commands of the same names. They are sent with `run`.
  const exec: any = client.getFeature(ExecuteCommandRequest.method);
  exec.initialize = () => undefined;
  try {
    await client.start();
    checkVersion(context, command);
  } catch (e: any) {
    const reason = /ENOENT/.test(String(e?.message ?? e)) ? "not found" : String(e?.message ?? e);
    const pick = await vscode.window.showErrorMessage(
      `Could not start \`${command} lsp\` (${reason}). Install rastrum, or set rastrum.serverPath.`,
      "Open settings",
    );
    if (pick) vscode.commands.executeCommand("workbench.action.openSettings", "rastrum.serverPath");
    client = undefined;
  }
  context.subscriptions.push({ dispose: () => client?.stop() });
}

async function run<T>(command: string, ...args: unknown[]): Promise<T | undefined> {
  if (!client) {
    vscode.window.showErrorMessage("The Rastrum language server is not running.");
    return undefined;
  }
  try {
    return await client.sendRequest<T>("workspace/executeCommand", { command, arguments: args });
  } catch (e: any) {
    vscode.window.showErrorMessage(`Rastrum: ${e?.message ?? e}`);
    return undefined;
  }
}

function activeRastrum(): vscode.TextEditor | undefined {
  const e = vscode.window.activeTextEditor;
  if (e && e.document.languageId === "rastrum") return e;
  return vscode.window.visibleTextEditors.find((e) => e.document.languageId === "rastrum");
}

async function preview(context: vscode.ExtensionContext, inBrowser: boolean, layout?: string) {
  const editor = activeRastrum();
  if (!editor) return;
  await editor.document.save().then(undefined, () => undefined);
  const r = await run<{ url: string }>("rastrum.preview", editor.document.uri.toString(), ...(layout ? [layout] : []));
  if (!r) return;
  previewUrl = r.url;
  const external = await vscode.env.asExternalUri(vscode.Uri.parse(r.url));
  const openIn = vscode.workspace.getConfiguration("rastrum").get<string>("preview.openIn", "editor");
  if (inBrowser || openIn === "browser") {
    vscode.env.openExternal(external);
    return;
  }
  if (panel) {
    panel.reveal(vscode.ViewColumn.Beside, true);
  } else {
    panel = vscode.window.createWebviewPanel("rastrumPreview", "Rastrum preview", { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true }, {
      enableScripts: true,
      retainContextWhenHidden: true,
    });
    panel.iconPath = new vscode.ThemeIcon("open-preview");
    panel.onDidDispose(() => {
      panel = undefined;
      run("rastrum.stopPreview");
    });
  }
  const origin = `${external.scheme}://${external.authority}`;
  panel.title = `Preview ${layout ?? editor.document.fileName.split(/[\\/]/).pop()}`;
  panel.webview.html = `<!DOCTYPE html><html><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; frame-src ${origin}; style-src 'unsafe-inline';">
<style>html,body,iframe{margin:0;padding:0;border:0;width:100%;height:100%;overflow:hidden}</style></head>
<body><iframe src="${external.toString(true)}"></iframe></body></html>`;
}

/** Ask for one of the layouts that the project's rastrum.toml defines. */
async function pickLayout(): Promise<string | undefined> {
  const editor = activeRastrum();
  if (!editor) return undefined;
  const layouts = await run<{ id: string; name: string | null; template: string; parts: string[] | null }[]>("rastrum.layouts", editor.document.uri.toString());
  if (!layouts) return undefined;
  if (!layouts.length) {
    vscode.window.showInformationMessage("The project's rastrum.toml defines no layouts: add a [layouts.name] table to it.");
    return undefined;
  }
  const items = layouts.map((l) => ({ label: l.id, description: l.name ?? undefined, detail: `${l.template}: ${l.parts?.join(", ") ?? "every part"}` }));
  return (await vscode.window.showQuickPick(items, { placeHolder: "Layout" }))?.label;
}

async function exportAs(format: string, layout?: string) {
  const editor = activeRastrum();
  if (!editor) return;
  await editor.document.save().then(undefined, () => undefined);
  const r = await vscode.window.withProgress({ location: vscode.ProgressLocation.Window, title: `Rastrum: exporting ${format === "mid" ? "MIDI" : format.toUpperCase()}` }, () =>
    run<{ path: string; paths?: string[] }>("rastrum.export", editor.document.uri.toString(), format, ...(layout ? [layout] : [])),
  );
  if (!r) return;
  const pick = await vscode.window.showInformationMessage(`Wrote ${(r.paths ?? [r.path]).join(", ")}`, "Open", "Reveal");
  const uri = vscode.Uri.file(r.path);
  if (pick === "Open") vscode.env.openExternal(uri);
  if (pick === "Reveal") vscode.commands.executeCommand("revealFileInOS", uri);
}

/** Read a file of another program into a new score beside it, and open that. */
async function importFile(from?: vscode.Uri) {
  const files = from ? [from] : await vscode.window.showOpenDialog({ title: "Import", openLabel: "Import", filters: { "MusicXML and MIDI": ["musicxml", "xml", "mxl", "mid", "midi"] } });
  if (!files?.length) return;
  const r = await vscode.window.withProgress({ location: vscode.ProgressLocation.Window, title: "Rastrum: importing" }, () =>
    run<{ path: string; notes: string[] }>("rastrum.import", files[0].toString()),
  );
  if (!r) return;
  await vscode.window.showTextDocument(vscode.Uri.file(r.path));
  if (r.notes.length) vscode.window.showWarningMessage(`Not in the score as in the file: ${r.notes.join("; ")}`);
}

export async function activate(context: vscode.ExtensionContext) {
  const sub = context.subscriptions;
  // A status bar button for the preview, like the editor title's. Its tooltip
  // names the `rastrum` that runs.
  const item = (status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 100));
  item.text = "$(open-preview) Rastrum";
  item.tooltip = "Open the Rastrum preview";
  item.command = "rastrum.preview";
  sub.push(item);
  await startClient(context);
  sub.push(vscode.commands.registerCommand("rastrum.preview", () => preview(context, false)));
  sub.push(vscode.commands.registerCommand("rastrum.previewInBrowser", () => preview(context, true)));
  sub.push(
    vscode.commands.registerCommand("rastrum.previewLayout", async () => {
      const layout = await pickLayout();
      if (layout) await preview(context, false, layout);
    }),
    vscode.commands.registerCommand("rastrum.exportLayout", async () => {
      const layout = await pickLayout();
      if (layout) await exportAs("pdf", layout);
    }),
  );
  sub.push(vscode.commands.registerCommand("rastrum.exportPdf", () => exportAs("pdf")));
  sub.push(vscode.commands.registerCommand("rastrum.exportSvg", () => exportAs("svg")));
  sub.push(vscode.commands.registerCommand("rastrum.exportPng", () => exportAs("png")));
  sub.push(vscode.commands.registerCommand("rastrum.exportMusicXml", () => exportAs("musicxml")));
  sub.push(vscode.commands.registerCommand("rastrum.exportMxl", () => exportAs("mxl")));
  sub.push(vscode.commands.registerCommand("rastrum.exportMidi", () => exportAs("mid")));
  sub.push(vscode.commands.registerCommand("rastrum.import", (uri?: vscode.Uri) => importFile(uri)));
  sub.push(
    vscode.commands.registerCommand("rastrum.exportParts", async () => {
      const editor = activeRastrum();
      if (!editor) return;
      const r = await vscode.window.withProgress({ location: vscode.ProgressLocation.Notification, title: "Rastrum: engraving the score and every part" }, () =>
        run<{ path: string }>("rastrum.exportParts", editor.document.uri.toString()),
      );
      if (r) vscode.window.showInformationMessage(`Wrote the full score and the parts in ${r.path}`);
    }),
  );
  sub.push(
    vscode.commands.registerCommand("rastrum.profile", async () => {
      const editor = activeRastrum();
      if (!editor) return;
      const r = await run<{ markdown: string }>("rastrum.profile", editor.document.uri.toString());
      if (!r) return;
      const doc = await vscode.workspace.openTextDocument({ language: "markdown", content: r.markdown });
      await vscode.commands.executeCommand("markdown.showPreview", doc.uri);
    }),
  );
  sub.push(
    vscode.commands.registerCommand("rastrum.newScore", async () => {
      const templates = (await run<{ id: string; title: string; doc: string; snippet: string }[]>("rastrum.templates")) ?? [];
      type Template = (typeof templates)[number];
      const own: vscode.QuickPickItem & { t?: Template } = { label: "For an Ensemble…", detail: "Write who plays in the shorthand of orchestras, bands and choirs" };
      const pick = await vscode.window.showQuickPick([own, ...templates.map((t) => ({ label: t.title, detail: t.doc, t }))], {
        placeHolder: "Start a score for an ensemble, or from a template",
      });
      if (!pick) return;
      if (!pick.t) {
        const players = await vscode.window.showInputBox({
          title: "Who plays?",
          prompt: "Winds - brass - percussion - others - strings, choirs, or instruments by name",
          placeHolder: "2.2.2.2 - 4.2.3.1 - timp.perc(2) - hp - strings, or SATB.pf, or 2vn.va.vc",
          ignoreFocusOut: true,
        });
        if (!players) return;
        const made = await run<{ source: string; notes: string[] }>("rastrum.ensemble", players);
        if (!made) return;
        await vscode.window.showTextDocument(await vscode.workspace.openTextDocument({ language: "rastrum", content: made.source }));
        if (made.notes.length) vscode.window.showInformationMessage(made.notes.join(" "));
        return;
      }
      const doc = await vscode.workspace.openTextDocument({ language: "rastrum", content: "" });
      const editor = await vscode.window.showTextDocument(doc);
      editor.insertSnippet(new vscode.SnippetString(pick.t.snippet));
    }),
  );
  sub.push(
    vscode.commands.registerCommand("rastrum.toggleFollowCursor", async () => {
      const c = vscode.workspace.getConfiguration("rastrum");
      await c.update("preview.followCursor", !c.get<boolean>("preview.followCursor", true), vscode.ConfigurationTarget.Global);
    }),
  );
  sub.push(
    vscode.commands.registerCommand("rastrum.restartServer", async () => {
      await client?.stop();
      await startClient(context);
    }),
  );
  sub.push(
    vscode.workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration("rastrum")) client?.sendNotification("workspace/didChangeConfiguration", { settings: { rastrum: settings() } });
    }),
  );
  // The preview follows the cursor.
  let timer: NodeJS.Timeout | undefined;
  sub.push(
    vscode.window.onDidChangeTextEditorSelection((e) => {
      if (!panel && !previewUrl) return;
      if (e.textEditor.document.languageId !== "rastrum") return;
      if (!vscode.workspace.getConfiguration("rastrum").get<boolean>("preview.followCursor", true)) return;
      clearTimeout(timer);
      timer = setTimeout(() => {
        const pos = e.selections[0].active;
        run("rastrum.reveal", e.textEditor.document.uri.toString(), { line: pos.line, character: pos.character });
      }, 80);
    }),
  );
  const update = () => (activeRastrum() ? item.show() : item.hide());
  sub.push(vscode.window.onDidChangeActiveTextEditor(update));
  update();
}

export function deactivate() {
  return client?.stop();
}
