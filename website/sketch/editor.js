// The source: a plain text area, so that typing, undo, the clipboard and screen
// readers work as anywhere else, with the coloured text drawn behind it.

const $ = id => document.getElementById(id);
const code = $('code'), numbers = $('numbers'), colours = $('colours'), area = $('text');

let lines = [''];     // the text, by lines
let tokens = [[]];    // the colours of each: [length, class]
let drawn = [];       // what each line of `colours` shows: { text, tokens }

export const text = () => area.value;
export const cursor = () => area.selectionEnd;
export const focus = () => area.focus({ preventScroll: true });

// Where `a` and `b` differ: from `start`, `old` characters became `new`.
function difference(a, b) {
  const most = Math.min(a.length, b.length);
  let start = 0, end = 0;
  while (start < most && a[start] === b[start]) start++;
  while (end < most - start && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
  return { start, old: a.length - start - end, new: b.length - start - end };
}

// Move a range along with an edit; null if its text was rewritten.
export function moved([start, end], edit) {
  const by = edit.new - edit.old;
  if (edit.start + edit.old <= start && !(edit.old === 0 && edit.start === start && start === end)) return [start + by, end + by];
  if (edit.start >= end) return [start, end];
  if (edit.start >= start && edit.start + edit.old <= end) return [start, end + by];
  return null;
}

function draw() {
  const made = [];
  for (let i = 0; i < lines.length; i++) {
    const was = drawn[i];
    if (was && was.text === lines[i] && was.tokens === tokens[i]) { made.push(was); continue; }
    const row = was?.row ?? colours.appendChild(document.createElement('div'));
    let at = 0;
    const spans = [];
    for (const [length, kind] of tokens[i] ?? []) {
      const part = lines[i].slice(at, at + length);
      if (!part) break;
      const span = document.createElement('span');
      span.textContent = part;
      if (kind) span.className = kind;
      spans.push(span);
      at += length;
    }
    if (at < lines[i].length || !spans.length) spans.push(document.createTextNode(lines[i].slice(at) || '\u200b'));
    row.replaceChildren(...spans);
    made.push({ row, text: lines[i], tokens: tokens[i] });
  }
  drawn.slice(lines.length).forEach(l => l.row.remove());
  drawn = made;
}

let before = '';

// Take in what the text area holds now. Returns the edit.
export function update() {
  const now = area.value;
  const edit = difference(before, now);
  before = now;
  const next = now.split('\n');
  // Until the engine has read them, new lines keep the colours of the old.
  const d = difference(lines, next);
  const kept = tokens.slice(d.start, d.start + d.old);
  tokens.splice(d.start, d.old, ...Array.from({ length: d.new }, (_, i) => kept[i] ?? []));
  // The rows below an edit move with their lines.
  if (d.new < d.old) drawn.splice(d.start + d.new, d.old - d.new).forEach(l => l.row.remove());
  if (d.new > d.old) {
    const below = drawn[d.start + d.old]?.row ?? null;
    drawn.splice(d.start + d.old, 0, ...Array.from({ length: d.new - d.old }, () => ({ row: colours.insertBefore(document.createElement('div'), below) })));
  }
  if (lines.length !== next.length) numbers.textContent = next.map((_, i) => i + 1).join('\n');
  lines = next;
  draw();
  return edit;
}

// The colours of the whole text, as the engine has read it.
export function colour(all) {
  tokens = lines.map((_, i) => all[i] ?? []);
  draw();
}

// Put `insert` at `start` to `end`, as if it were typed: Undo takes it back.
export function replace(start, end, insert) {
  focus();
  area.setSelectionRange(start, end);
  if (start === end && !insert) return;
  const done = insert ? document.execCommand('insertText', false, insert) : document.execCommand('delete');
  if (!done) {
    area.setRangeText(insert, start, end, 'end');
    area.dispatchEvent(new InputEvent('input', { inputType: 'insertReplacementText' }));
  }
}

export function select(start, end = start) {
  focus();
  area.setSelectionRange(start, end);
  show(start);
}

// The line of a place in the text, and the place in the line.
function place(offset) {
  let line = 0;
  while (line < lines.length - 1 && offset > lines[line].length) offset -= lines[line++].length + 1;
  return [line, Math.min(offset, lines[line].length)];
}

export function range(start, end) {
  const r = document.createRange();
  const find = offset => {
    let [line, at] = place(offset);
    const nodes = document.createTreeWalker(drawn[line].row, NodeFilter.SHOW_TEXT);
    let node = nodes.nextNode();
    for (let next; at > node.length && (next = nodes.nextNode()); node = next) at -= node.length;
    return [node, Math.min(at, node.length)];
  };
  r.setStart(...find(start));
  r.setEnd(...find(end));
  return r;
}

// The box of a place in the text, in the window.
export function box(offset) {
  const r = range(offset, offset);
  const b = r.getBoundingClientRect();
  const row = drawn[place(offset)[0]].row.getBoundingClientRect();
  // An empty range has no box in some browsers.
  return b.height ? new DOMRect(b.left, row.top, 0, row.height) : new DOMRect(row.left, row.top, 0, row.height);
}

// The place in the text at a point of the window; null if there is none.
export function at(x, y) {
  const top = colours.getBoundingClientRect().top;
  const height = drawn[0].row.getBoundingClientRect().height;
  const line = Math.floor((y - top) / height);
  if (line < 0 || line >= lines.length || !lines[line]) return null;
  const start = lines.slice(0, line).reduce((n, l) => n + l.length + 1, 0);
  const left = i => range(start + i, start + i + 1).getBoundingClientRect();
  let [low, high] = [0, lines[line].length - 1];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (left(middle).right <= x) low = middle + 1; else high = middle;
  }
  const b = left(low);
  return x >= b.left && x <= b.right ? start + low : null;
}

// Scroll a place in the text into view.
export function show(offset) {
  const b = box(offset), view = code.getBoundingClientRect(), left = view.left + numbers.offsetWidth;
  if (b.top < view.top + b.height) code.scrollTop -= view.top + b.height - b.top;
  if (b.bottom > view.bottom - b.height) code.scrollTop += b.bottom - view.bottom + b.height;
  if (b.left < left + 8) code.scrollLeft -= left + 40 - b.left;
  if (b.left > view.right - 24) code.scrollLeft += b.left - view.right + 60;
}

// Underline ranges of the text, where the browser can.
export function mark(name, ranges) {
  if (!globalThis.CSS?.highlights) return;
  const seen = ranges.map(([start, end]) => {
    // An empty range shows at the character beside it.
    if (start === end) { if (end < before.length && before[end] !== '\n') end++; else if (start && before[start - 1] !== '\n') start--; }
    return range(start, end);
  });
  CSS.highlights.set(name, new Highlight(...seen));
}

// A step of indentation for the selected lines, or out of it.
export function indent(out) {
  const [from, to] = [area.selectionStart, area.selectionEnd];
  if (from === to && !out) return replace(from, to, '  ');
  eachLine(from, to, l => out ? l.replace(/^ {1,2}/, '') : l && '  ' + l);
}

export function comment() {
  const [from, to] = [area.selectionStart, area.selectionEnd];
  const start = before.lastIndexOf('\n', from - 1) + 1;
  const all = before.slice(start, to).split('\n').filter(l => l.trim());
  const on = all.length > 0 && all.every(l => /^\s*\/\//.test(l));
  eachLine(from, to, l => on ? l.replace(/^(\s*)\/\/ ?/, '$1') : l.trim() ? l.replace(/^\s*/, '$&// ') : l);
}

function eachLine(from, to, change) {
  const start = before.lastIndexOf('\n', from - 1) + 1;
  let end = before.indexOf('\n', to);
  if (end < 0) end = before.length;
  const old = before.slice(start, end), now = old.split('\n').map(change).join('\n');
  if (old === now) return;
  const by = now.length - old.length;
  replace(start, end, now);
  if (from === to) area.setSelectionRange(Math.max(start, from + by), Math.max(start, to + by));
  else area.setSelectionRange(start, start + now.length);
}

// A new line, indented as this one, and a step more after an open bracket; a
// bracket right after the cursor goes on a line of its own.
export function newline() {
  const [from, to] = [area.selectionStart, area.selectionEnd];
  const line = before.slice(before.lastIndexOf('\n', from - 1) + 1, from);
  const space = line.match(/^[ \t]*/)[0];
  const opened = /[[({]\s*$/.test(line), closes = opened && /^[\])}]/.test(before.slice(to));
  const first = '\n' + space + (opened ? '  ' : '');
  replace(from, to, first + (closes ? '\n' + space : ''));
  if (closes) area.setSelectionRange(from + first.length, from + first.length);
}

export { area, code };
