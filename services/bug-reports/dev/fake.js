// What Cloudflare and GitHub are to the relay, in memory.
import { generateKeyPairSync, verify } from "node:crypto";

const keys = generateKeyPairSync("rsa", { modulusLength: 2048 });

export function environment() {
  const store = new Map();
  return {
    store,
    GITHUB_REPO: "o/r",
    GITHUB_APP_ID: "42\n",
    // As GitHub hands it out.
    GITHUB_PRIVATE_KEY: keys.privateKey.export({ type: "pkcs1", format: "pem" }),
    BURST: { limit: async () => ({ success: true }) },
    FILES: {
      get: async (k, type) => (store.has(k) ? (type === "arrayBuffer" ? store.get(k).buffer : store.get(k)) : null),
      put: async (k, v) => void store.set(k, v),
      delete: async (k) => void store.delete(k),
    },
  };
}

/** Stand in for GitHub. Returns the issues made. */
export function github({ fails = false } = {}) {
  const issues = [];
  globalThis.fetch = async (url, { headers, body }) => {
    const token = headers.Authorization.replace("Bearer ", "");
    const path = url.replace("https://api.github.com", "");
    if (path === "/repos/o/r/issues") {
      if (token !== "installed" || fails) return new Response("no", { status: 403 });
      issues.push(JSON.parse(body));
      return Response.json({ html_url: `https://github.com/o/r/issues/${issues.length}` }, { status: 201 });
    }
    const [head, claim, signature] = token.split(".");
    if (!verify("RSA-SHA256", Buffer.from(`${head}.${claim}`), keys.publicKey, Buffer.from(signature, "base64url"))) return new Response("who?", { status: 401 });
    if (JSON.parse(Buffer.from(claim, "base64url")).iss !== "42") return new Response("who?", { status: 401 });
    if (path === "/repos/o/r/installation") return Response.json({ id: 7 });
    if (path === "/app/installations/7/access_tokens") return Response.json({ token: "installed" });
    return new Response("?", { status: 404 });
  };
  return issues;
}
