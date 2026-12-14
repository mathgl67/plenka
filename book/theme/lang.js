// The language switch in the menu bar: the same page in the other book.
// Both books have the same file names, under .../en/ and .../fr/.
(function () {
    "use strict";
    var langs = [["en", "English"], ["fr", "Français"]];
    var path = window.location.pathname;
    var m = path.match(/^(.*\/)(en|fr)(\/.*)?$/);
    if (!m) return;
    var base = m[1], current = m[2], rest = m[3] || "/";
    var right = document.querySelector(".menu-bar .right-buttons");
    if (!right) return;
    var box = document.createElement("div");
    box.className = "lang-switch";
    box.setAttribute("aria-label", current === "fr" ? "Langue" : "Language");
    langs.forEach(function (l) {
        var el;
        if (l[0] === current) {
            el = document.createElement("span");
            el.className = "current";
        } else {
            el = document.createElement("a");
            el.href = base + l[0] + rest + window.location.hash;
            el.hreflang = l[0];
        }
        el.lang = l[0];
        el.textContent = l[1];
        box.appendChild(el);
    });
    right.insertBefore(box, right.firstChild);
})();
