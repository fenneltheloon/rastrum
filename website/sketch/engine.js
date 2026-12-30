// The engine's two workers, as the page sees them.

// Both run the same program, so it is fetched and compiled once.
export const engineModule = (async () => {
  const response = await fetch('rastrum.wasm');
  if (!response.ok) throw new Error(`rastrum.wasm: ${response.status}`);
  return WebAssembly.compileStreaming(response);
})();
engineModule.catch(() => {}); // The page says so.

export class Engine {
  #worker;
  #waiting = new Map();
  #last = 0;

  constructor() { this.restart(); }

  // Give up on what is running and start again. What was asked is answered
  // with null.
  restart() {
    this.#worker?.terminate();
    this.#waiting.forEach(done => done(null));
    this.#waiting.clear();
    const worker = this.#worker = new Worker('worker.js');
    worker.onmessage = ({ data }) => {
      this.#waiting.get(data.id)?.(data);
      this.#waiting.delete(data.id);
    };
    engineModule.then(module => worker.postMessage({ module }), () => {});
  }

  // { answer, bytes }, or { crash } if the engine broke, or null.
  async ask(request) {
    await engineModule;
    return new Promise(done => {
      const id = ++this.#last;
      this.#waiting.set(id, done);
      this.#worker.postMessage({ id, request });
    });
  }
}

// Runs `work` once at a time: asked again meanwhile, it runs once more after,
// for what is then the latest.
export function latest(work) {
  let running = false, again = false;
  return async function run() {
    if (running) { again = true; return; }
    running = true;
    try {
      do { again = false; await work(); } while (again);
    } finally {
      running = false;
    }
  };
}
