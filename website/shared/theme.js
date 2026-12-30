// The button in the header that switches between the system's theme, light and
// dark. Load it in the <head>, without `defer`, so that a page never shows in
// the wrong theme first.
//
// A choice of light or dark lasts for the pages of this address opened in this
// tab, and is forgotten when the tab is closed. The book does the same
// (docs/templates/rastrum.js).
{
  const root = document.documentElement;
  const names = { auto: "Theme: same as the system", light: "Theme: light", dark: "Theme: dark" };
  const order = Object.keys(names);
  // A browser can refuse to store anything.
  const attempt = (f) => { try { return f(); } catch { return null; } };

  let theme = "auto";
  const button = document.createElement("button");
  button.type = "button";
  button.addEventListener("click", () => {
    const next = order[(order.indexOf(theme) + 1) % order.length];
    attempt(() => next === "auto" ? sessionStorage.removeItem("theme") : sessionStorage.setItem("theme", next));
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

  show(attempt(() => sessionStorage.getItem("theme")));
  document.addEventListener("DOMContentLoaded", () => {
    pictures();
    document.querySelector(".site-header nav")?.append(button);
  });
}
