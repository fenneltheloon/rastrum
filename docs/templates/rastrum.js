// Click a page of an engraved example to see it full width; click again to shrink.
document.addEventListener("click", (e) => {
  const page = e.target.closest(".rastrum-page");
  if (page) page.classList.toggle("zoomed");
});

// The theme: the system's, until a click on one of the two buttons, and again
// after a second click on the same one. The site's own script would keep the
// choice for good. Here it lasts for the pages opened in this tab.
{
  const root = document.documentElement;
  const system = matchMedia("(prefers-color-scheme: light)");
  // A browser can refuse to store anything.
  const attempt = (f) => { try { return f(); } catch { return null; } };
  let chosen = attempt(() => sessionStorage.getItem("theme"));
  const show = () => {
    attempt(() => localStorage.removeItem("starlight-theme"));
    root.dataset.themeActive = chosen ?? "auto";
    root.dataset.theme = chosen ?? (system.matches ? "light" : "dark");
  };
  document.addEventListener("click", (e) => {
    // (The search button has the same class.)
    const button = e.target.closest(".theme-button:not(#search-toggle)");
    if (!button) return;
    e.stopPropagation();
    const theme = button.id.replace("theme-", "");
    chosen = chosen === theme ? null : theme;
    attempt(() => chosen ? sessionStorage.setItem("theme", chosen) : sessionStorage.removeItem("theme"));
    show();
  }, true);
  show();
  // After the site's own script, which shows the system's theme.
  document.addEventListener("DOMContentLoaded", show);
  system.addEventListener("change", () => setTimeout(show));
}

// Search in the reference: each command, setting, element, instrument and
// diagnostic by its name, then by what it does. The lists of the reference
// have them all, in lines with `data-ref`; they are read when the search is
// first used. The site's own search knows only whole pages, and its results
// come after these.
document.addEventListener("DOMContentLoaded", () => {
  const box = document.getElementById("searchbar");
  const list = document.getElementById("searchresults");
  const header = document.getElementById("searchresults-header");
  if (!box || !list || !header) return;
  const LISTS = ["commands", "style", "elements", "instruments", "diagnostics"];
  const MOST = 12;
  let items;
  const read = async (name) => {
    const answer = await fetch(`${window.path_to_root}reference/${name}.html`);
    if (!answer.ok) return [];
    const page = new DOMParser().parseFromString(await answer.text(), "text/html");
    return [...page.querySelectorAll("[data-ref]")].map((line) => ({
      kind: line.dataset.ref,
      shown: line.dataset.ref === "setting" ? line.dataset.name : line.querySelector("a").textContent,
      names: line.dataset.name.toLowerCase(),
      doc: line.dataset.doc ?? line.querySelector(".ref-doc")?.textContent ?? "",
      href: line.querySelector("a").getAttribute("href"),
    }));
  };
  const load = () => (items ??= Promise.all(LISTS.map((l) => read(l).catch(() => []))).then((l) => l.flat()));

  // Lower is better; Infinity is no match. `beams thickness`, `#fermata` and
  // `beams.thick` all find what they mean.
  const rank = (item, words) => {
    const names = item.names.split(/[ .]/).concat(item.names);
    const parts = item.names.split(/[ .-]/);
    const doc = item.doc.toLowerCase();
    let sum = 0;
    for (const w of words) {
      if (names.includes(w)) sum += 0;
      else if (names.some((n) => n.startsWith(w))) sum += 1;
      else if (parts.some((n) => n.startsWith(w))) sum += 2;
      else if (w.length > 2 && item.names.includes(w)) sum += 3;
      else if (w.length > 2 && doc.includes(w)) sum += 6;
      else return Infinity;
    }
    return sum + item.names.length / 1000;
  };
  const row = (item) => {
    const li = document.createElement("li");
    li.className = "ref-result";
    const kind = document.createElement("span");
    kind.className = "ref-result-kind";
    kind.textContent = item.kind;
    const link = document.createElement("a");
    link.href = item.href;
    link.textContent = item.shown;
    // On the same page nothing loads, so the results have to go by hand.
    link.addEventListener("click", () => {
      if (link.pathname === location.pathname) document.getElementById("search-toggle")?.click();
    });
    const doc = document.createElement("span");
    doc.className = "teaser";
    doc.textContent = item.doc;
    li.append(kind, link, doc);
    return li;
  };
  const show = async () => {
    const typed = box.value;
    const words = typed.toLowerCase().split(/[\s()[\]:,]+/).map((w) => w.replace(/^#|^-(?=.)/, "").replace(/\.$/, "")).filter(Boolean);
    const all = words.length ? await load() : [];
    // Typing went on while the lists were on their way.
    if (box.value !== typed) return;
    const found = all.map((item) => [rank(item, words), item]).filter(([r]) => r !== Infinity).sort(([a], [b]) => a - b);
    list.querySelectorAll(".ref-result").forEach((li) => li.remove());
    const pages = list.children.length;
    list.prepend(...found.slice(0, MOST).map(([, item]) => row(item)));
    if (found.length) {
      const more = found.length > MOST ? `the best ${MOST} of ${found.length}` : found.length;
      header.textContent = `In the reference: ${more}. Pages: ${pages}.`;
    }
    watch.takeRecords();
  };
  // The site's search empties the list and writes its header for each word.
  const watch = new MutationObserver(show);
  watch.observe(header, { childList: true });
  box.addEventListener("focus", load);
});

// Bring the current page into view in the list of pages, which is long.
document.addEventListener("DOMContentLoaded", () => {
  const current = document.querySelector('.sidebar-content a[aria-current="page"]');
  let pane = current?.parentElement;
  while (pane && !/auto|scroll/.test(getComputedStyle(pane).overflowY)) pane = pane.parentElement;
  if (!pane || pane === document.documentElement || pane === document.body) return;
  const [at, box] = [current.getBoundingClientRect(), pane.getBoundingClientRect()];
  if (at.bottom > box.bottom || at.top < box.top) pane.scrollTop += at.top - box.top - box.height / 3;
});
