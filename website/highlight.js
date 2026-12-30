// Colours Rastrum code as HTML, with the grammar of the VS Code extension, and
// Typst documents with Rastrum blocks in them:
//
//   node website/highlight.js a.ras b.typ     # writes a.html and b.html
//
// Each coloured token gets a class for its kind (`c-type`, `c-number`, …),
// and website/shared/rastrum.css has the colours.
import { readFileSync, writeFileSync } from "node:fs";
import { createHighlighter } from "shiki";

const kinds = {
  comment: ["comment", "punctuation.definition.comment"],
  operator: ["keyword.operator"],
  keyword: ["keyword", "storage", "entity.name.tag", "support.function", "entity.name.function", "variable.function", "markup.heading", "entity.name.section"],
  type: ["entity.name.type", "support.type", "support.class", "entity.other.attribute-name", "variable.other.member", "entity.name.label", "support.constant", "variable.parameter"],
  number: ["constant.numeric", "constant.language", "constant.character", "constant.other"],
  string: ["string", "markup.raw", "markup.inline.raw"],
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
const highlighter = await createHighlighter({ themes: [theme], langs: ["typst", { ...grammar, name: "rastrum", embeddedLangs: ["typst"] }] });
const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

for (const file of process.argv.slice(2)) {
  const source = readFileSync(file, "utf8").trimEnd();
  const colours = (code, lang) => highlighter.codeToTokens(code, { lang, theme: "kinds" }).tokens;
  // Typst's grammar does not know the Rastrum in a document's blocks: each
  // block, and the closing fence, is coloured by itself.
  const tokens = file.endsWith(".typ")
    ? source.split(/(?<=^```rastrum)\n|\n(?=```$)|(?<=^```)\n/m).flatMap((code, i, all) =>
        code === "```" ? [[{ content: code, color: colour(names.indexOf("string")) }]]
        : colours(code, all[i - 1]?.endsWith("```rastrum") ? "rastrum" : "typst"))
    : colours(source, "rastrum");
  const lines = tokens.map((line) =>
    line.map(({ content, color }) => {
      const kind = names[names.findIndex((_, i) => colour(i) === color?.toLowerCase())];
      return kind && content.trim() ? `<span class="c-${kind}">${escape(content)}</span>` : escape(content);
    }).join(""));
  writeFileSync(file.replace(/\.(ras|typ)$/, ".html"), lines.join("\n") + "\n");
}
