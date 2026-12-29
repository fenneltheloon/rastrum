import assert from "node:assert/strict";
import { test } from "node:test";

import relay, { issue } from "../src/index.js";
import { environment, github } from "../dev/fake.js";

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 1, 2, 3]);

async function send(env, { id = "0123456789abcdef", title = "Slurs", body = "They collide.", files = {} } = {}) {
  const form = new FormData();
  for (const [k, v] of Object.entries({ id, title, body })) form.set(k, v);
  for (const [name, bytes] of Object.entries(files)) form.set(name, new Blob([bytes]), name);
  const encoded = new Response(form);
  const bytes = await encoded.arrayBuffer();
  const headers = { "Content-Type": encoded.headers.get("Content-Type"), "Content-Length": String(bytes.byteLength), "CF-Connecting-IP": "192.0.2.1" };
  const response = await relay.fetch(new Request("https://relay.test/reports", { method: "POST", headers, body: bytes }), env);
  return [response.status, await response.json()];
}

test("a report becomes an issue that shows its files", async () => {
  const env = environment();
  const issues = github();
  const [status, { url }] = await send(env, { body: "See\n\n![Page 1](preview-1.png)", files: { "preview-1.png": PNG } });
  assert.deepEqual([status, url], [201, "https://github.com/o/r/issues/1"]);
  assert.deepEqual([issues[0].title, issues[0].labels], ["Slurs", ["bug"]]);
  const link = /!\[Page 1\]\((https:\/\/relay\.test\/files\/[^)]+\.png)\)/.exec(issues[0].body)[1];
  const file = await relay.fetch(new Request(link), env);
  assert.equal(file.headers.get("Content-Type"), "image/png");
  assert.deepEqual(new Uint8Array(await file.arrayBuffer()), PNG);
});

test("a report sent twice is filed once", async () => {
  const env = environment();
  const issues = github();
  await send(env);
  assert.deepEqual(await send(env), [200, { url: "https://github.com/o/r/issues/1" }]);
  assert.equal(issues.length, 1);
});

test("nothing is kept of a report GitHub does not take", async () => {
  const env = environment();
  github({ fails: true });
  const [status, { error }] = await send(env, { files: { "preview-1.png": PNG } });
  assert.equal(status, 502);
  assert.ok(!error.includes("403"), error);
  assert.deepEqual([...env.store.keys()].filter((k) => !k.startsWith("count:")), []);
});

test("refuses what is no report", async () => {
  const env = environment();
  const issues = github();
  const cases = [
    [400, { title: " " }],
    [400, { id: "../x" }],
    [413, { title: "x".repeat(201) }],
    [413, { body: "x".repeat(62_001) }],
    [413, { files: { "export-1.svg": new Uint8Array(9 << 20) } }],
    [415, { files: { "page.html": PNG } }],
    [415, { files: { "preview-1.png": new TextEncoder().encode("<script>") } }],
    [415, { files: { "a.constructor": PNG } }],
  ];
  for (const [status, what] of cases) assert.equal((await send(env, what))[0], status, JSON.stringify(what).slice(0, 80));
  assert.equal(issues.length, 0);
  for (const path of ["/", "/files/", "/files/count:x", "/files/../reports"]) {
    assert.equal((await relay.fetch(new Request(`https://relay.test${path}`), env)).status, 404, path);
  }
});

test("one address files ten reports a day, and none in a burst", async () => {
  const env = environment();
  github();
  const id = (n) => n.toString(16).padStart(16, "0");
  for (let n = 0; n < 10; n++) assert.equal((await send(env, { id: id(n) }))[0], 201);
  assert.equal((await send(env, { id: id(10) }))[0], 429);
  assert.ok(![...env.store.keys()].some((k) => k.includes("192.0.2.1")), "addresses are hashed");
  const burst = { ...environment(), BURST: { limit: async () => ({ success: false }) } };
  assert.equal((await send(burst))[0], 429);
});

test("mentions ping nobody, and scores stay as they are", () => {
  const out = issue("Hi @octocat\n```\n#cue(@flute)\n![x](a.png)\n```\n@you ![x](a.png)", new Map([["a.png", "U"]]));
  assert.ok(out.startsWith("Hi @\u200boctocat\n```\n#cue(@flute)\n![x](a.png)\n```\n@\u200byou ![x](U)\n"), out);
  assert.ok(issue("```\nopen", new Map()).startsWith("```\nopen\n```\n"));
});
