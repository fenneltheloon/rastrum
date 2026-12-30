// Colours Rastrum code as HTML, with the grammar of the VS Code extension:
//
//   node website/highlight.js a.ras b.ras     # writes a.html and b.html
//
// Each coloured token gets a class for its kind (`c-type`, `c-number`, …),
// and website/shared/rastrum.css has the colours.
import { readFileSync, writeFileSync } from "node:fs";
import { createHighlighter } from "shiki";

const kinds = {
  comment: ["comment", "punctuation.definition.comment"],
  operator: ["keyword.operator"],
  keyword: ["keyword", "storage", "entity.name.tag", "support.function", "entity.name.function", "variable.function"],
  type: ["entity.name.type", "support.type", "support.class", "entity.other.attribute-name", "variable.other.member", "entity.name.label", "support.constant", "variable.parameter"],
  number: ["constant.numeric", "constant.language", "constant.character", "constant.other"],
  string: ["string", "markup.raw"],
};
// A colour stands for each kind, to find it again in the tokens.
const names = Object.keys(kinds);
const colour = (i) => `#0000${(i + 1).toString(16).padStart(2, "0")}`;
const theme = {
  name: "kinds",
  type: "light",
  colors: { "editor.foreground": "#000000", "editor.background": "#ffffff" },
  tokenColors: names.map((name, i) => ({ scope: kinds[name], settings: { foreground: colour(i) } })),
};
const grammar = JSON.parse(readFileSync(new URL("../editors/vscode/syntaxes/rastrum.tmLanguage.json", import.meta.url)));
const highlighter = await createHighlighter({ themes: [theme], langs: [{ ...grammar, name: "rastrum" }] });
const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

for (const file of process.argv.slice(2)) {
  const { tokens } = highlighter.codeToTokens(readFileSync(file, "utf8").trimEnd(), { lang: "rastrum", theme: "kinds" });
  const lines = tokens.map((line) =>
    line.map(({ content, color }) => {
      const kind = names[names.findIndex((_, i) => colour(i) === color?.toLowerCase())];
      return kind && content.trim() ? `<span class="c-${kind}">${escape(content)}</span>` : escape(content);
    }).join(""));
  writeFileSync(file.replace(/\.ras$/, ".html"), lines.join("\n") + "\n");
}
