// Apply stored appearance before the styles and app render. HTML supplies the defaults.
(function () {
  try {
    const theme = localStorage.getItem("claude-ctl.theme") === "dark" ? "dark" : "light";
    const palette = localStorage.getItem("claude-ctl.palette") || "teal";
    const font = localStorage.getItem("claude-ctl.font") === "system" ? "system" : "ChillRoundM";
    const root = document.documentElement;
    root.dataset.tone = theme;
    root.dataset.theme = theme;
    root.dataset.palette = palette;
    root.dataset.font = font;
  } catch {
    // Storage can be unavailable; keep the defaults from index.html.
  }
})();
