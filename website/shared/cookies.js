// The notice about Cloudflare's cookies, at the bottom of every page of the
// three addresses. Cloudflare sets them with the page itself, before anything
// here runs, so the notice informs and has nothing to switch off. A copy of the
// site elsewhere has no such cookies, and shows no notice.
//
// "OK" lasts as long as a choice of theme (theme.js): for the pages of this
// address opened in this tab.
if (/(^|\.)rastrum-engraver\.org$/.test(location.hostname)) {
  // A browser can refuse to store anything.
  const attempt = (f) => { try { return f(); } catch { return null; } };
  document.addEventListener("DOMContentLoaded", () => {
    if (attempt(() => sessionStorage.getItem("cookies-ok"))) return;
    const notice = document.createElement("aside");
    notice.className = "cookies";
    notice.setAttribute("aria-label", "Cookies");
    notice.innerHTML = `<p>Cloudflare, which protects this site, sets essential cookies to tell people from bots. By using the site you agree to them. There are no others. <a href="https://developers.cloudflare.com/fundamentals/reference/policies-compliances/cloudflare-cookies/">About these cookies</a></p><button type="button">OK</button>`;
    notice.querySelector("button").addEventListener("click", () => {
      attempt(() => sessionStorage.setItem("cookies-ok", "yes"));
      notice.remove();
    });
    document.body.append(notice);
  });
}
