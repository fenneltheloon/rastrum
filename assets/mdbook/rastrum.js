// Click a page of an engraved example to see it full width; click again to shrink.
document.addEventListener("click", (e) => {
  const page = e.target.closest(".rastrum-page");
  if (page) page.classList.toggle("zoomed");
});
