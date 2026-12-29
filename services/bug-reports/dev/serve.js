// The relay on this computer, with GitHub only pretended: to try the editor
// with. `node dev/serve.js`, then start the editor with
// RASTRUM_REPORT_URL=http://127.0.0.1:8787. `--fail` refuses every report.
import { createServer } from "node:http";

import relay from "../src/index.js";
import { environment, github } from "./fake.js";

const port = Number(process.env.PORT ?? 8787);
const env = environment();
const issues = github({ fails: process.argv.includes("--fail") });

createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const body = ["GET", "HEAD"].includes(req.method) ? undefined : Buffer.concat(chunks);
  const response = await relay.fetch(new Request(`http://${req.headers.host}${req.url}`, { method: req.method, headers: req.headers, body }), env);
  res.writeHead(response.status, Object.fromEntries(response.headers));
  res.end(Buffer.from(await response.arrayBuffer()));
  if (response.status === 201) console.log(`# ${issues.at(-1).title}\n\n${issues.at(-1).body}\n`);
}).listen(port, "127.0.0.1", () => console.log(`http://127.0.0.1:${port}`));
