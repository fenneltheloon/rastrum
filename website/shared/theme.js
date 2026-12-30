// The button in the header that switches between the system's theme, light and
// dark. Load it in the <head>, without `defer`, so that a page never shows in
// the wrong theme first.
//
// Only a choice of light or dark is kept, in this browser's own storage, and is
// never sent anywhere. Back on the system's theme, nothing is kept.
{
  const root = document.documentElement;
  const names = { auto: "Theme: same as the system", light: "Theme: light", dark: "Theme: dark" };
  const order = Object.keys(names);
  // A browser can refuse to store anything.
  const stored = () => { try { return localStorage.getItem("theme"); } catch { return null; } };
  const store = (theme) => {
    try { theme === "auto" ? localStorage.removeItem("theme") : localStorage.setItem("theme", theme); } catch {}
  };

  let theme = "auto";
  const button = document.createElement("button");
  button.type = "button";
  button.addEventListener("click", () => {
    const next = order[(order.indexOf(theme) + 1) % order.length];
    store(next);
    show(next);
  });

  // A <picture> with a dark version follows the system by itself: its
  // condition is replaced for a chosen theme.
  const system = "(prefers-color-scheme: dark)";
  function pictures() {
    for (const source of document.querySelectorAll("source[data-dark], source[media*='prefers-color-scheme: dark']")) {
      source.dataset.dark = "";
      source.media = { auto: system, light: "not all", dark: "all" }[theme];
    }
  }

  function show(chosen) {
    theme = order.includes(chosen) ? chosen : "auto";
    if (theme === "auto") delete root.dataset.theme;
    else root.dataset.theme = theme;
    button.className = `icon icon-${theme}`;
    button.title = names[theme];
    button.setAttribute("aria-label", names[theme]);
    pictures();
  }

  show(stored());
  // Another tab of this address changed it.
  addEventListener("storage", (e) => { if (e.key === "theme") show(e.newValue); });
  document.addEventListener("DOMContentLoaded", () => {
    pictures();
    document.querySelector(".site-header nav")?.append(button);
  });
}
