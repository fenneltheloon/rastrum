// Files bug reports from the desktop editor as GitHub issues, so that the
// person who writes one needs no GitHub account. A Cloudflare Worker.
//
//   POST /reports        form data: id, title, body and the files, each under
//                        the name the body links to. Answers { "url": … }.
//   GET  /files/<name>   a file of a report, which the issue shows.
//
// Anyone can call it, and what it writes is public: it limits how much it
// takes, checks what the files are, and pings nobody.

const LIMITS = {
  title: 200,
  body: 62_000,
  files: 6,
  // All the files of a report together.
  bytes: 8 << 20,
  // Reports a day, from one address and from everyone.
  address: 10,
  everyone: 100,
};

const DAY = 24 * 60 * 60;

/** The files a report may hold, and how each begins. */
const KINDS = {
  png: { type: "image/png", starts: [0x89, 0x50, 0x4e, 0x47], inline: true },
  pdf: { type: "application/pdf", starts: [0x25, 0x50, 0x44, 0x46] },
  mxl: { type: "application/vnd.recordare.musicxml", starts: [0x50, 0x4b] },
  // Text, and never shown as a page: these could hold scripts.
  svg: { type: "text/plain; charset=utf-8" },
  musicxml: { type: "text/plain; charset=utf-8" },
};

export default {
  async fetch(request, env) {
    const { pathname } = new URL(request.url);
    try {
      if (pathname.startsWith("/files/") && ["GET", "HEAD"].includes(request.method)) {
        return await file(pathname.slice("/files/".length), env);
      }
      if (pathname === "/reports" && request.method === "POST") {
        return await report(request, env);
      }
      return answer(404, { error: "There is nothing here." });
    } catch (e) {
      if (e instanceof Refused) return answer(e.status, { error: e.message });
      console.error(e);
      return answer(502, { error: "The report could not be filed on GitHub." });
    }
  },
};

class Refused extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

const answer = (status, body) => Response.json(body, { status, headers: { "Cache-Control": "no-store" } });

async function report(request, env) {
  // With room for the form around the files. Without a length, as in a
  // stream, it could be of any size.
  const length = Number(request.headers.get("Content-Length") ?? NaN);
  if (!(length <= LIMITS.bytes + 200_000)) throw new Refused(413, "The report is too large.");
  const address = request.headers.get("CF-Connecting-IP") ?? "unknown";
  if (!(await env.BURST.limit({ key: address })).success) throw new Refused(429, "Too many reports at once. Try again in a minute.");

  const form = await request.formData().catch(() => {
    throw new Refused(400, "This is not a report.");
  });
  const text = (name) => (typeof form.get(name) === "string" ? form.get(name) : "");
  const id = text("id");
  const title = text("title").replace(/\s+/g, " ").trim();
  const body = text("body").trim();
  if (!/^[0-9a-f]{16,64}$/.test(id) || !title || !body) throw new Refused(400, "The report has no title or no text.");
  if (title.length > LIMITS.title || body.length > LIMITS.body) throw new Refused(413, "The report is too long.");
  const files = await attached(form);

  // Sent again because the first answer was lost: it is filed already.
  const done = await env.FILES.get(`sent:${id}`);
  if (done) return answer(200, { url: done });

  await count(address, env);
  const origin = new URL(request.url).origin;
  const kept = [];
  try {
    const links = new Map();
    for (const f of files) {
      const key = `${crypto.randomUUID()}.${f.kind}`;
      await env.FILES.put(`file:${key}`, f.bytes);
      kept.push(`file:${key}`);
      links.set(f.name, `${origin}/files/${key}`);
    }
    const url = await fileIssue(title, issue(body, links), env);
    await env.FILES.put(`sent:${id}`, url, { expirationTtl: DAY });
    return answer(201, { url });
  } catch (e) {
    await Promise.allSettled(kept.map((k) => env.FILES.delete(k)));
    throw e;
  }
}

async function attached(form) {
  const files = [];
  let bytes = 0;
  for (const [name, value] of form.entries()) {
    if (typeof value === "string") continue;
    const kind = /^[a-z0-9-]{1,40}\.([a-z]+)$/.exec(name)?.[1];
    const known = Object.hasOwn(KINDS, kind ?? "") ? KINDS[kind] : undefined;
    const content = new Uint8Array(await value.arrayBuffer());
    if (!known || known.starts?.some((b, i) => content[i] !== b)) throw new Refused(415, "The report has a file of a kind it cannot have.");
    bytes += content.length;
    files.push({ name, kind, bytes: content });
  }
  if (files.length > LIMITS.files || bytes > LIMITS.bytes) throw new Refused(413, "The files are too large.");
  return files;
}

/** Count this report, or refuse it. Addresses are only kept hashed, for a day. */
async function count(address, env) {
  const today = new Date().toISOString().slice(0, 10);
  const hash = hex(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(`${today} ${address} ${env.GITHUB_PRIVATE_KEY}`)));
  for (const [key, most] of [[`count:${today}:${hash}`, LIMITS.address], [`count:${today}`, LIMITS.everyone]]) {
    const n = Number((await env.FILES.get(key)) ?? 0);
    if (n >= most) throw new Refused(429, "There were too many reports today. Try again tomorrow.");
    await env.FILES.put(key, String(n + 1), { expirationTtl: 2 * DAY });
  }
}

const hex = (buffer) => [...new Uint8Array(buffer)].map((b) => b.toString(16).padStart(2, "0")).join("");

/** The text of the issue: links to the files, and no one mentioned. */
export function issue(body, links) {
  let fence = "";
  const lines = body.split("\n").map((line) => {
    const mark = /^(`{3,})/.exec(line)?.[1];
    if (fence) {
      if (mark && mark.length >= fence.length && line.trim() === mark) fence = "";
      // `@flute` in a score is a part, and in a block of code it pings nobody.
      return line;
    }
    if (mark) {
      fence = mark;
      return line;
    }
    for (const [name, url] of links) line = line.replaceAll(`](${name})`, `](${url})`);
    return line.replace(/@(?=[\w-])/g, "@\u200b");
  });
  // Otherwise what follows would be code too.
  if (fence) lines.push(fence);
  lines.push("", "---", "_Sent from the desktop editor. Its writer may have no GitHub account, and may not see an answer here._");
  return lines.join("\n");
}

async function file(name, env) {
  const kind = /^[0-9a-f-]{36}\.([a-z]+)$/.exec(name)?.[1];
  const known = Object.hasOwn(KINDS, kind ?? "") ? KINDS[kind] : undefined;
  const bytes = known && (await env.FILES.get(`file:${name}`, "arrayBuffer"));
  if (!bytes) return answer(404, { error: "There is no such file." });
  return new Response(bytes, {
    headers: {
      "Content-Type": known.type,
      "Content-Disposition": known.inline ? "inline" : `attachment; filename="report.${kind}"`,
      "Content-Security-Policy": "default-src 'none'; sandbox",
      "X-Content-Type-Options": "nosniff",
      "Cache-Control": "public, max-age=86400",
    },
  });
}

// ── GitHub ──────────────────────────────────────────────────────────────

async function github(path, token, body) {
  const response = await fetch(`https://api.github.com${path}`, {
    method: body === undefined ? "GET" : "POST",
    headers: { Authorization: `Bearer ${token}`, Accept: "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28", "User-Agent": "rastrum-bug-reports" },
    body: body && JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`GitHub answered ${response.status} to ${path}: ${await response.text()}`);
  return response.json();
}

async function fileIssue(title, body, env) {
  const app = await appToken(env.GITHUB_APP_ID, env.GITHUB_PRIVATE_KEY);
  const { id } = await github(`/repos/${env.GITHUB_REPO}/installation`, app);
  const { token } = await github(`/app/installations/${id}/access_tokens`, app, { permissions: { issues: "write" } });
  const made = await github(`/repos/${env.GITHUB_REPO}/issues`, token, { title, body, labels: ["bug"] });
  return made.html_url;
}

/** The token with which the GitHub App says who it is. */
export async function appToken(app, pem) {
  const base64url = (bytes) => btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replaceAll("=", "");
  const json = (o) => base64url(new TextEncoder().encode(JSON.stringify(o)));
  const now = Math.floor(Date.now() / 1000);
  // A minute back, for clocks that differ.
  const claim = `${json({ alg: "RS256", typ: "JWT" })}.${json({ iat: now - 60, exp: now + 300, iss: String(app).trim() })}`;
  const key = await crypto.subtle.importKey("pkcs8", pkcs8(pem), { name: "RSASSA-PKCS1-v1_5", hash: "SHA-256" }, false, ["sign"]);
  const signature = await crypto.subtle.sign("RSASSA-PKCS1-v1_5", key, new TextEncoder().encode(claim));
  return `${claim}.${base64url(new Uint8Array(signature))}`;
}

/** The key as WebCrypto wants it. GitHub's download is the older PKCS #1. */
function pkcs8(pem) {
  const der = Uint8Array.from(atob(pem.replace(/-----[^-]+-----|\s/g, "")), (c) => c.charCodeAt(0));
  if (!pem.includes("BEGIN RSA PRIVATE KEY")) return der;
  const tagged = (tag, ...parts) => {
    const content = parts.flatMap((p) => [...p]);
    const n = content.length;
    return [tag, ...(n < 128 ? [n] : n < 256 ? [0x81, n] : [0x82, n >> 8, n & 255]), ...content];
  };
  const rsa = [0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00];
  return new Uint8Array(tagged(0x30, [0x02, 0x01, 0x00], rsa, tagged(0x04, der)));
}
