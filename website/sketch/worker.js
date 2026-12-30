// Runs the engine (crates/rastrum-web) off the page's thread. The page starts
// two of these: one engraves, the other colours, completes and checks what is
// typed meanwhile. See crates/rastrum-web/src/abi.rs for how it is called.

// Above this the engine is started afresh: its memory only ever grows.
const MEMORY = 1.5 * 2 ** 30;

const encoder = new TextEncoder();
const decoder = new TextDecoder();
let module, engine, panic;

function start() {
  panic = null;
  engine = new WebAssembly.Instance(module, {
    page: {
      now: Date.now,
      panicked(at, length) { panic = decoder.decode(new Uint8Array(engine.memory.buffer, at, length)); },
    },
  }).exports;
  engine.start();
}

function ask(request) {
  const text = encoder.encode(JSON.stringify(request));
  const room = engine.room(text.length);
  new Uint8Array(engine.memory.buffer, room, text.length).set(text);
  const at = engine.ask();
  const [json, bytes] = new Uint32Array(engine.memory.buffer.slice(at, at + 8));
  const answer = JSON.parse(decoder.decode(new Uint8Array(engine.memory.buffer, at + 8, json)));
  return { answer, bytes: engine.memory.buffer.slice(at + 8 + json, at + 8 + json + bytes) };
}

onmessage = ({ data }) => {
  if (data.module) {
    module = data.module;
    start();
    return;
  }
  try {
    const { answer, bytes } = ask(data.request);
    postMessage({ id: data.id, answer, bytes }, [bytes]);
    if (engine.memory.buffer.byteLength > MEMORY) start();
  } catch (e) {
    // A mistake in the engine: it cannot go on, but a new one can.
    const crash = panic ?? String(e);
    start();
    postMessage({ id: data.id, crash });
  }
};
