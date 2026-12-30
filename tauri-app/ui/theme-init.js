(function () {
  try {
    var pref = localStorage.getItem("heron.uiTheme") || "dark";
    var resolved = pref === "system"
      ? (window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark")
      : pref;
    if (resolved !== "light" && resolved !== "dark") resolved = "dark";
    document.documentElement.setAttribute("data-theme", resolved);
  } catch (_) {}
})();
