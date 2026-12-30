// The playground: the desktop editor, reduced to one score that lives only in
// this page. No cookies, no storage, and no requests but for its own files.

import * as editor from './editor.js';
import { Engine, engineModule, latest } from './engine.js';

const $ = id => document.getElementById(id);
const PAUSE = 90;       // how long typing pauses before it is engraved (ms)
const PATIENCE = 8000;  // how long an engraving may hold up a newer one (ms)

const engraver = new Engine();   // engraves, exports, and knows the pages
const helper = new Engine();     // colours, completes, checks, explains

let problems = [];
let stops = [];         // what Tab goes to next, from a completion
let part = '';          // the part on show; '' for the full score
let touched = false;    // whether there is anything to lose

const message = (text, bad = false) => { $('message').textContent = text; $('message').classList.toggle('bad', bad); };
const BROKEN = 'The engraver stopped on this score, which is a mistake in Rastrum, not in the score.';

// Engraving --------------------------------------------------------------------

const pages = $('pages');
let shown = [];         // { id, url, div, img } for each page
let engraving = 0;      // when the running one started
let last = null;        // what was engraved last: text and part

const engrave = latest(async () => {
  const text = editor.text();
  if (last && last.text === text && last.part === part) return;
  engraving = performance.now();
  const slow = setTimeout(() => { $('busy').hidden = false; }, 250);
  const result = await engraver.ask({ op: 'compile', text, part: part || null, known: shown.map(p => p.id) });
  clearTimeout(slow);
  $('busy').hidden = true;
  engraving = 0;
  if (!result) return;
  last = { text, part };
  const { answer, bytes, crash } = result;
  const error = crash ? `${BROKEN}\n\n${crash}` : answer.error && plain(answer.error);
  $('error').hidden = !error;
  $('error').textContent = error ?? '';
  if (!error) showPages(answer.pages, bytes, answer.guide);
  $('export').disabled = !!error;
});

// The compiler's message without what only means something on a command line.
const plain = error => error.replaceAll('--> /score.ras:', '--> line ').replace(/\n*error: could not engrave [^\n]*\s*$/, '').trim();

let pause;
function changed() {
  clearTimeout(pause);
  pause = setTimeout(() => {
    check();
    // A score that takes this long would keep the newer one waiting.
    if (engraving && performance.now() - engraving > PATIENCE) engraver.restart();
    engrave();
  }, PAUSE);
}

function showPages(list, bytes, guide) {
  $('loading')?.remove();
  pages.querySelector('.guide')?.remove();
  if (guide) {
    const p = document.createElement('div');
    p.className = 'guide';
    p.append(...prose(`**This score has no music yet.** ${guide[0].toUpperCase()}${guide.slice(1)}`));
    pages.prepend(p);
  }
  const old = new Map(shown.map(p => [p.id, p.url]));
  const next = list.map((page, i) => {
    const url = page.svg ? URL.createObjectURL(new Blob([bytes.slice(...page.svg)], { type: 'image/svg+xml' })) : old.get(page.id);
    let { div, img } = shown[i] ?? {};
    if (!div) {
      div = document.createElement('div');
      div.className = 'page';
      img = document.createElement('img');
      img.alt = `Page ${i + 1} of the score`;
      img.draggable = false;
      div.append(img);
      div.addEventListener('click', e => jump([...pages.querySelectorAll('.page')].indexOf(div), e));
      pages.append(div);
    }
    div.style.aspectRatio = `${page.width} / ${page.height}`;
    div.style.setProperty('--width', `${page.width * 1.7}px`);
    if (shown[i]?.id !== page.id) {
      // Swapped once it is drawn, so that nothing flickers.
      const fresh = new Image();
      fresh.src = url;
      fresh.decode().catch(() => {}).then(() => { if (shown[i]?.url === url) img.src = url; });
    }
    return { id: page.id, url, div, img };
  });
  shown.slice(next.length).forEach(p => p.div.remove());
  shown = next;
  // The old picture may still be on show for a moment.
  const used = new Set(next.map(p => p.url));
  const unused = [...old.values()].filter(url => !used.has(url));
  setTimeout(() => unused.forEach(url => URL.revokeObjectURL(url)), 5000);
  reveal();
}

async function jump(page, e) {
  const b = shown[page].div.getBoundingClientRect();
  const text = editor.text();
  const found = await engraver.ask({ op: 'jump', text, page, x: (e.clientX - b.left) / b.width, y: (e.clientY - b.top) / b.height });
  if (!found?.answer || text !== editor.text()) return;
  view('code');
  editor.select(found.answer[0]);
}

// Box what the cursor is at, and bring it into view if the cursor moved.
let revealed = -1;
const reveal = latest(async () => {
  if (!shown.length || engraving) return;
  const at = editor.cursor();
  const found = await engraver.ask({ op: 'reveal', text: editor.text(), at });
  pages.querySelector('.here')?.remove();
  const b = found?.answer;
  if (!b || !shown[b.page]) return;
  const here = document.createElement('div');
  here.className = 'here';
  Object.assign(here.style, { left: `${b.x * 100}%`, top: `${b.y * 100}%`, width: `${b.w * 100}%`, height: `${b.h * 100}%` });
  shown[b.page].div.append(here);
  if (at === revealed) return;
  revealed = at;
  const r = here.getBoundingClientRect(), v = pages.getBoundingClientRect();
  const away = (from, to, low, high) => from < low + 12 || to > high - 12;
  if (v.height && away(r.top, r.bottom, v.top, v.bottom)) pages.scrollBy({ top: (r.top + r.bottom - v.top - v.bottom) / 2, behavior: calm() });
  if (v.width && away(r.left, r.right, v.left, v.right)) pages.scrollBy({ left: (r.left + r.right - v.left - v.right) / 2, behavior: calm() });
});
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth';

let zoom = 1;
function setZoom(to) {
  zoom = Math.min(6, Math.max(0.25, to));
  pages.style.setProperty('--zoom', zoom);
}
$('in').onclick = () => setZoom(zoom * 1.2);
$('out').onclick = () => setZoom(zoom / 1.2);
$('fit').onclick = () => setZoom(1);
pages.addEventListener('wheel', e => {
  if (!e.ctrlKey && !e.metaKey) return;
  e.preventDefault();
  setZoom(zoom * Math.exp(-e.deltaY / 400));
}, { passive: false });

$('view').onchange = () => { part = $('view').value; engrave(); };

// Problems ---------------------------------------------------------------------

const check = latest(async () => {
  const text = editor.text();
  const result = await helper.ask({ op: 'check', text });
  if (!result?.answer || text !== editor.text()) return;
  problems = result.answer.problems;
  showProblems();
  const parts = result.answer.parts, options = $('view').options;
  if (parts.join('\n') !== [...options].slice(1).map(o => o.value).join('\n')) {
    $('view').replaceChildren(options[0], ...parts.map(p => new Option(p, p)));
    if (!parts.includes(part)) part = '';
    $('view').value = part;
    engrave();
  }
});

function mark() {
  for (const kind of ['error', 'warning', 'info']) editor.mark(kind, problems.filter(p => p.severity === kind).map(p => p.range));
}

function showProblems() {
  mark();
  const count = $('count'), list = $('problems');
  const errors = problems.filter(p => p.severity === 'error').length, others = problems.length - errors;
  const many = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;
  count.textContent = [errors && many(errors, 'error'), others && many(others, 'warning')].filter(Boolean).join(', ') || 'No problems';
  count.className = errors ? 'error' : others ? 'warning' : '';
  count.disabled = !problems.length;
  if (!problems.length) openProblems(false);
  list.replaceChildren(...problems.map(p => {
    const row = document.createElement('li');
    row.className = p.severity;
    const go = document.createElement('button');
    go.type = 'button';
    go.append(...prose(`Line ${p.line}: ${p.message}`));
    go.onclick = () => editor.select(...p.range);
    row.append(go);
    for (const f of p.fixes) {
      const fix = document.createElement('button');
      fix.type = 'button';
      fix.className = 'fix';
      fix.textContent = f.text && f.text.length < 30 && !f.text.includes('\n') ? `Change to ${f.text}` : f.title;
      fix.title = f.title;
      fix.onclick = () => editor.replace(...f.range, f.text);
      row.append(fix);
    }
    return row;
  }));
}

function openProblems(on) {
  $('problems').hidden = !on;
  $('count').setAttribute('aria-expanded', on);
}
$('count').onclick = () => openProblems($('problems').hidden);

function nextProblem(back) {
  if (!problems.length) return;
  const at = editor.cursor(), all = problems.map(p => p.range).sort((a, b) => a[0] - b[0]);
  const next = back ? all.findLast(r => r[0] < at) ?? all.at(-1) : all.find(r => r[0] > at) ?? all[0];
  editor.select(next[0]);
}

function fixHere() {
  const at = editor.cursor();
  const f = problems.filter(p => p.range[0] <= at && at <= p.range[1]).flatMap(p => p.fixes)[0];
  if (f) editor.replace(...f.range, f.text);
}

// Text -------------------------------------------------------------------------

// The colours as the helper has them: it sends what changed since the last time.
let read = [];
const colour = latest(async () => {
  const text = editor.text();
  const result = await helper.ask({ op: 'highlight', text });
  if (!result?.answer) { read = []; return; }
  const { had, at, old, lines } = result.answer;
  if (had !== read.length) read = [];  // the helper started afresh
  read.splice(at, old, ...lines);
  if (text === editor.text()) { editor.colour(read); mark(); }
});

let typing = false;     // the edit comes from the keyboard
editor.area.addEventListener('input', e => {
  const edit = editor.update();
  touched = true;
  stops = stops.map(r => editor.moved(r, edit)).filter(Boolean);
  problems = problems.flatMap(p => {
    const range = editor.moved(p.range, edit);
    const fixes = p.fixes.flatMap(f => { const r = editor.moved(f.range, edit); return r ? [{ ...f, range: r }] : []; });
    return range ? [{ ...p, range, fixes }] : [];
  });
  mark();
  colour();
  changed();
  hideHover();
  editor.show(editor.cursor());
  const typed = e.inputType === 'insertText' ? e.data : e.inputType?.startsWith('delete') ? null : undefined;
  if (typing && !e.isComposing && typed !== undefined) suggest(typed); else closeList();
  typing = false;
});
editor.area.addEventListener('beforeinput', () => { typing = !inserting; });
let inserting = false;  // the page itself is changing the text
function insert(...edit) {
  inserting = true;
  editor.replace(...edit);
  inserting = false;
}

let at = 0;
function cursorMoved() {
  if (editor.cursor() === at) return;
  at = editor.cursor();
  reveal();
}
document.addEventListener('selectionchange', cursorMoved);
for (const event of ['selectionchange', 'keyup', 'pointerup']) editor.area.addEventListener(event, cursorMoved);
editor.area.addEventListener('pointerdown', () => { closeList(); hideHover(); stops = []; });
editor.area.addEventListener('blur', () => closeList());

// Completions ------------------------------------------------------------------

const list = $('list');
let items = [], chosen = 0;

async function suggest(typed, asked = false) {
  const text = editor.text(), at = editor.cursor();
  const result = await helper.ask({ op: 'complete', text, at, typed, open: !list.hidden, asked });
  if (text !== editor.text() || at !== editor.cursor()) return;
  items = result?.answer ?? [];
  if (!items.length) return closeList();
  list.replaceChildren(...items.map((item, i) => {
    const row = document.createElement('div');
    row.id = `item-${i}`;
    row.setAttribute('role', 'option');
    const name = document.createElement('b'), detail = document.createElement('span');
    name.textContent = item.label;
    detail.textContent = item.detail;
    row.append(name, detail);
    row.addEventListener('pointerdown', e => { e.preventDefault(); accept(i); });
    return row;
  }));
  list.hidden = false;
  choose(0);
  const b = editor.box(item0()), size = list.getBoundingClientRect();
  list.style.left = `${Math.max(8, Math.min(b.left - 10, innerWidth - size.width - 8))}px`;
  list.style.top = `${b.bottom + size.height + 8 > innerHeight && b.top > size.height ? b.top - size.height - 4 : b.bottom + 4}px`;
}
const item0 = () => Math.min(items[0].replace[0], editor.text().length);

function choose(i) {
  chosen = (i + items.length) % items.length;
  [...list.children].forEach((row, i) => row.setAttribute('aria-selected', i === chosen));
  list.children[chosen].scrollIntoView({ block: 'nearest' });
  editor.area.setAttribute('aria-activedescendant', `item-${chosen}`);
}

function closeList() {
  list.hidden = true;
  editor.area.removeAttribute('aria-activedescendant');
}

function accept(i) {
  const item = items[i];
  closeList();
  insert(...item.replace, item.insert);
  stops = item.stops.map(([a, b]) => [a + item.replace[0], b + item.replace[0]]);
  nextStop();
}

function nextStop() {
  const stop = stops.shift();
  if (stop) editor.select(...stop);
  return !!stop;
}

// Keys -------------------------------------------------------------------------

let leave = false;      // Escape, then Tab, leaves the text for the next control
editor.area.addEventListener('keydown', e => {
  if (e.isComposing) return;
  const command = e.ctrlKey || e.metaKey, open = !list.hidden;
  const wasLeaving = leave;
  if (e.key !== 'Shift') leave = false;
  const act = () => {
    switch (e.key) {
      case 'Escape': if (open) closeList(); else { leave = true; stops = []; hideHover(); } return true;
      case 'ArrowDown': return open && !command && (choose(chosen + 1), true);
      case 'ArrowUp': return open && !command && (choose(chosen - 1), true);
      case 'Enter':
        if (command || e.shiftKey || e.altKey) return false;
        if (open) accept(chosen); else own(editor.newline);
        return true;
      case 'Tab':
        if (wasLeaving || command || e.altKey) return false;
        if (open && !e.shiftKey) accept(chosen);
        else if (e.shiftKey || !nextStop()) own(() => editor.indent(e.shiftKey));
        return true;
      case 'ArrowLeft': case 'ArrowRight': case 'Home': case 'End': closeList(); return false;
      case ' ': return e.ctrlKey && (suggest(null, true), true);
      case '/': return command && (own(editor.comment), true);
      case '.': return command && (own(fixHere), true);
    }
    return false;
  };
  if (act()) e.preventDefault();
});
function own(change) {
  inserting = true;
  change();
  inserting = false;
}

addEventListener('keydown', e => {
  const command = (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey;
  if (e.key === 'F8') nextProblem(e.shiftKey);
  else if (command && e.key === 's') message('The playground does not save: export the score, or copy its text.');
  else if (command && e.key === 'e') download('pdf');
  else return;
  e.preventDefault();
});

// Hovering ---------------------------------------------------------------------

const hover = $('hover');
let rest;
const hideHover = () => { clearTimeout(rest); hover.hidden = true; };
editor.area.addEventListener('pointermove', e => {
  if (e.pointerType !== 'mouse' || e.buttons) return hideHover();
  clearTimeout(rest);
  const over = editor.at(e.clientX, e.clientY);
  if (!hover.hidden && !(over >= hover.range?.[0] && over < hover.range?.[1])) hover.hidden = true;
  if (over !== null && hover.hidden) rest = setTimeout(() => explain(over), 400);
});
editor.area.addEventListener('pointerleave', hideHover);
editor.code.addEventListener('scroll', () => { hideHover(); closeList(); });

async function explain(over) {
  const text = editor.text();
  const result = await helper.ask({ op: 'hover', text, at: over });
  if (text !== editor.text()) return;
  const wrong = problems.filter(p => p.range[0] <= over && over <= p.range[1]);
  const name = { error: 'Error', warning: 'Warning', info: 'Note' };
  const parts = wrong.flatMap(p => [`**${name[p.severity]}** ${p.message}`, ...p.notes]);
  if (result?.answer) parts.push(result.answer.doc);
  if (!parts.length) return;
  hover.replaceChildren(...prose(parts.join('\n\n')));
  hover.range = result?.answer?.range ?? wrong[0].range;
  hover.hidden = false;
  const b = editor.box(hover.range[0]), size = hover.getBoundingClientRect();
  hover.style.left = `${Math.max(8, Math.min(b.left, innerWidth - size.width - 8))}px`;
  hover.style.top = `${b.top > size.height + 8 ? b.top - size.height - 4 : b.bottom + 4}px`;
}

// The Markdown of the documentation: paragraphs, lists, code, bold, italics.
function prose(markdown) {
  const inline = text => text.split(/(`[^`]+`|\*\*[^*]+\*\*|\*[^*\s][^*]*\*|\[[^\]]+\]\([^)]+\))/).filter(Boolean).map(t => {
    const as = (tag, content) => { const e = document.createElement(tag); e.textContent = content; return e; };
    if (/^`.+`$/s.test(t)) return as('code', t.slice(1, -1));
    if (/^\*\*.+\*\*$/s.test(t)) return as('strong', t.slice(2, -2));
    if (/^\*.+\*$/s.test(t)) return as('em', t.slice(1, -1));
    return document.createTextNode(t.replace(/^\[([^\]]+)\]\([^)]+\)$/, '$1'));
  });
  return markdown.split(/(```[^\n]*\n[\s\S]*?```)|\n{2,}/).filter(t => t?.trim()).map(t => {
    const fence = t.match(/^```[^\n]*\n([\s\S]*?)\n?```$/);
    const block = document.createElement(fence ? 'pre' : 'p');
    if (fence) block.textContent = fence[1];
    else t.trim().split('\n').forEach((l, i) => block.append(...(i ? [document.createElement('br')] : []), ...inline(l.replace(/^- /, '• '))));
    return block;
  });
}

// Menus ------------------------------------------------------------------------

for (const menu of document.querySelectorAll('.menu')) {
  const [button, box] = menu.children;
  const choices = () => [...box.querySelectorAll('[role=menuitem]')];
  const open = on => { box.hidden = !on; button.setAttribute('aria-expanded', on); };
  button.onclick = () => { open(box.hidden); if (!box.hidden) choices()[0].focus(); };
  menu.addEventListener('focusout', e => { if (!menu.contains(e.relatedTarget)) open(false); });
  menu.addEventListener('keydown', e => {
    const all = choices(), i = all.indexOf(document.activeElement);
    if (e.key === 'Escape') { open(false); button.focus(); }
    else if (e.key === 'ArrowDown') { open(true); all[(i + 1) % all.length].focus(); }
    else if (e.key === 'ArrowUp') { open(true); all.at(i < 0 ? -1 : i - 1).focus(); }
    else return;
    e.preventDefault();
  });
  // Safari gives a clicked button no focus.
  box.addEventListener('pointerdown', e => e.preventDefault());
  box.addEventListener('click', e => {
    const item = e.target.closest('[role=menuitem]');
    if (!item) return;
    open(false);
    if (item.dataset.format) download(item.dataset.format);
    else if (item.dataset.example) example(item.dataset.example).then(put, e => message(String(e), true));
    else put(item.dataset.text);
  });
}

// A new text in place of all of it. Undo brings the old one back.
function put(text) {
  view('code');
  insert(0, editor.text().length, text);
  editor.select(0);
  editor.code.scrollTo(0, 0);
  pages.scrollTo(0, 0);
}

async function example(name) {
  const response = await fetch(`examples/${name}.ras`);
  if (!response.ok) throw new Error(`The example cannot be loaded (${response.status}).`);
  return (await response.text()).replaceAll('\r\n', '\n');
}

async function download(format) {
  message('Exporting…');
  const result = await engraver.ask({ op: 'export', text: editor.text(), part: part || null, format });
  const wrong = !result ? 'The export was interrupted: try again.' : result.crash ? `${BROKEN} ${result.crash}` : result.answer.error;
  if (wrong) return message(plain(wrong).split('\n')[0], true);
  const url = URL.createObjectURL(new Blob([result.bytes], { type: 'application/octet-stream' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = result.answer.name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 60000);
  message(`Exported ${result.answer.name}`);
}

// The window -------------------------------------------------------------------

const main = document.querySelector('main');
function view(what) {
  main.dataset.show = what;
  document.querySelectorAll('.tabs button').forEach(b => b.setAttribute('aria-pressed', b.dataset.show === what));
}
document.querySelectorAll('.tabs button').forEach(b => { b.onclick = () => view(b.dataset.show); });

const split = $('split');
function divide(share) {
  share = Math.round(Math.min(80, Math.max(20, share)));
  main.style.setProperty('--split', `${share}%`);
  split.setAttribute('aria-valuenow', share);
}
split.addEventListener('pointerdown', e => { split.setPointerCapture(e.pointerId); e.preventDefault(); });
split.addEventListener('pointermove', e => { if (split.hasPointerCapture(e.pointerId)) divide(e.clientX / innerWidth * 100); });
split.addEventListener('keydown', e => {
  const by = { ArrowLeft: -5, ArrowRight: 5 }[e.key];
  if (by) { divide(Number(split.getAttribute('aria-valuenow')) + by); e.preventDefault(); }
});

// Nothing is kept, so say so before it is lost.
addEventListener('beforeunload', e => { if (touched && editor.text().trim()) e.preventDefault(); });

// `#code=` with the source in base64url: how other pages link to a score. The
// browser does not send that part of an address to the server.
function linked() {
  const code = new URLSearchParams(location.hash.slice(1)).get('code');
  if (!code) return null;
  try {
    const bytes = Uint8Array.from(atob(code.replaceAll('-', '+').replaceAll('_', '/')), c => c.charCodeAt(0));
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes).replaceAll('\r\n', '\n');
  } catch {
    message('The score in this link cannot be read.', true);
    return null;
  }
}
addEventListener('hashchange', () => { const text = linked(); if (text !== null) put(text); });

const first = linked() ?? await example('minuet').catch(e => { message(String(e), true); return ''; });
// Unless something was typed already.
if (!editor.text()) {
  editor.area.value = first;
  editor.area.setSelectionRange(0, 0);
}
editor.update();
colour();
check();
engrave();

engineModule.catch(e => {
  $('loading').textContent = `The engraver could not be loaded (${e.message}). Reload the page to try again; an old browser may be too old for it.`;
});
helper.ask({ op: 'templates' }).then(({ answer }) => {
  $('templates').append(...answer.map(t => {
    const item = document.createElement('button');
    item.type = 'button';
    item.setAttribute('role', 'menuitem');
    item.dataset.text = t.text;
    item.title = t.doc;
    item.textContent = t.title;
    return item;
  }));
}).catch(() => {});
