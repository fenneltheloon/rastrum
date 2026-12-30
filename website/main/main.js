// Points the download button at the file for this computer. The files are the
// links in the page's own table, and nothing about the visitor is sent or kept.
const agent = navigator.userAgent;

// The names of scripts/system-name.sh; without a processor where the browser
// does not tell it (Safari and Firefox call every Mac an Intel Mac).
async function findSystem() {
  if (/Android|iPhone|iPad|CrOS/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1)) return null;
  const { architecture } = (await navigator.userAgentData?.getHighEntropyValues?.(["architecture"]).catch(() => null)) ?? {};
  const arm = architecture ? architecture === "arm" : /aarch64|arm64/i.test(agent);
  if (/Windows/.test(agent)) return arm ? "windows-arm64" : "windows-x64";
  if (/Macintosh/.test(agent)) return architecture ? (arm ? "macos-apple-silicon" : "macos-intel") : "macos";
  if (/Linux/.test(agent)) return arm ? "linux-arm64" : "linux-x64";
  return null;
}

const system = await findSystem();
const rows = system ? [...document.querySelectorAll(`tr[data-system^="${system}"]`)] : [];
if (rows.length) {
  for (const row of rows) row.classList.add("yours");
  // The desktop editor when the release has it, and the command otherwise.
  const links = rows.map((row) => row.querySelector('a[data-kind="editor"]') ?? row.querySelector('a[data-kind="cli"]')).filter(Boolean);
  const [first, second] = links;
  if (first) {
    const button = document.querySelector("#download-button");
    button.href = first.href;
    button.textContent = `Download for ${{ w: "Windows", m: "macOS", l: "Linux" }[system[0]]}`;
    const note = document.querySelector("#download-note");
    const name = (link) => link.closest("tr").querySelector("th").firstChild.textContent.trim();
    note.append(`${first.dataset.what} for ${name(first)}. `);
    if (second) {
      const other = document.createElement("a");
      other.href = second.href;
      other.textContent = name(second);
      note.append("Or for ", other, ". ");
    }
    const all = document.createElement("a");
    all.href = "#download";
    all.textContent = "All downloads";
    note.append(all);
  }
}
