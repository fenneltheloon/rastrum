// Runs the built engine as the page's worker does, on the repository's
// examples: node website/sketch/test/engine.mjs [folder of the built site]
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const site = process.argv[2] ?? new URL('../../../target/website/sketch', import.meta.url).pathname;
const module = new WebAssembly.Module(fs.readFileSync(`${site}/rastrum.wasm`));

// worker.js itself, with the few things of a browser that it uses.
let last;
const worker = vm.createContext({ WebAssembly, TextEncoder, TextDecoder, Uint8Array, Uint32Array, Date, JSON, String, postMessage: data => { last = data; } });
vm.runInContext(fs.readFileSync(`${site}/worker.js`, 'utf8'), worker);
worker.onmessage({ data: { module } });
function ask(request) {
  const start = performance.now();
  worker.onmessage({ data: { id: 1, request } });
  assert.equal(last.crash, undefined, last.crash);
  return { ...last.answer, data: last.answer, bytes: Buffer.from(last.bytes), ms: Math.round(performance.now() - start) };
}

const START = { pdf: '%PDF-', png: '\x89PNG' };
const folder = new URL('../../../examples/', import.meta.url).pathname;
const examples = fs.readdirSync(folder).filter(name => name.endsWith('.ras'));
assert(examples.length > 3);
for (const name of examples) {
  const text = fs.readFileSync(folder + name, 'utf8');
  const first = ask({ op: 'compile', text, part: null, known: [] });
  assert.equal(first.error, undefined, `${name}: ${first.error}`);
  for (const page of first.pages) assert(first.bytes.subarray(...page.svg).toString().startsWith('<svg'));
  const edited = ask({ op: 'compile', text: `${text}\n// edited`, part: null, known: first.pages.map(p => p.id) });
  assert(edited.pages.every(p => p.svg === null), `${name}: a comment changed the pages`);
  const { problems, parts } = ask({ op: 'check', text });
  assert.deepEqual(problems.filter(p => p.severity === 'error'), []);
  for (const [format, start] of Object.entries(START)) {
    const file = ask({ op: 'export', text, part: null, format });
    assert.equal(file.error, undefined);
    assert(file.bytes.toString('latin1').startsWith(file.name.endsWith('.zip') ? 'PK' : start), `${name}: ${file.name}`);
  }
  const part = ask({ op: 'export', text, part: parts[0], format: 'pdf' });
  assert.equal(part.name, `score-${parts[0]}.pdf`);
  console.log(`${name}: ${first.pages.length} page(s), ${first.ms} ms, again ${edited.ms} ms`);
}

// A mistake is an error, not a crash, and so is Typst code that needs a file.
assert.match(ask({ op: 'compile', text: '#part(flute)[ #stacato c4 ]', part: null, known: [] }).error, /stacato/);
assert.match(ask({ op: 'compile', text: '#include "other.ras"', part: null, known: [] }).error, /other\.ras/);
// Nor does deep nesting exhaust the stack.
const deep = `#part(flute)[ ${'#tuplet(3/2)[ '.repeat(60)}c8 ${']'.repeat(60)} ]`;
ask({ op: 'compile', text: deep, part: null, known: [] });
console.log('ok');
