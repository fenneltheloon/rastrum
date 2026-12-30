// The button in the header that switches between the system's theme, light and
// dark. Load it in the <head>, without `defer`, so that a page never shows in
// the wrong theme first.
//
// The choice is not kept: every page opens with the system's theme.
{
  const root = document.documentElement;
  const names = { auto: "Theme: same as the system", light: "Theme: light", dark: "Theme: dark" };
  const order = Object.keys(names);

  let theme = "auto";
  const button = document.createElement("button");
  button.type = "button";
  button.addEventListener("click", () => show(order[(order.indexOf(theme) + 1) % order.length]));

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
    theme = chosen;
    if (theme === "auto") delete root.dataset.theme;
    else root.dataset.theme = theme;
    button.className = `icon icon-${theme}`;
    button.title = names[theme];
    button.setAttribute("aria-label", names[theme]);
    pictures();
  }

  show("auto");
  document.addEventListener("DOMContentLoaded", () => {
    pictures();
    document.querySelector(".site-header nav")?.append(button);
  });
}
