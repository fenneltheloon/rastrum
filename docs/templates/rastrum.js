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
    const button = e.target.closest(".theme-button");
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
