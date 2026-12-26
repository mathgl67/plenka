// The choice of the guide's version in the menu bar, and a note on the pages
// that are not the latest release's. book/versions.sh writes VERSIONS before
// this ([folder, name], the latest release first) and gives each page its
// place: the guides of the earlier releases have it too.
(function () {
    "use strict";
    var me = document.currentScript, version = me.dataset.version;
    var root = new URL(me.dataset.up || "./", window.location.href);
    var french = document.documentElement.lang === "fr";
    // en/scan.html, in every version.
    var page = window.location.href.slice(root.href.length + version.length).split(/[?#]/)[0];
    var lang = page.split("/")[0] + "/";
    var right = document.querySelector(".menu-bar .right-buttons");
    if (!right || VERSIONS.length < 2) return;

    // A page the other version does not have: its first one.
    function go(folder) {
        var there = new URL(folder + page, root).href, first = new URL(folder + lang, root).href;
        fetch(there, { method: "HEAD" }).then(function (r) {
            window.location.href = r.ok ? there + window.location.hash : first;
        }, function () { window.location.href = first; });
    }

    var latest = VERSIONS[0];
    var select = document.createElement("select");
    select.setAttribute("aria-label", french ? "Version du guide" : "Version of the guide");
    select.style.cssText = "margin: 0 0.6em; padding: 0.1em 0.3em; font: inherit; font-size: 0.8em; color: var(--fg); background: var(--theme-popup-bg); border: 1px solid var(--theme-popup-border); border-radius: 4px; vertical-align: middle";
    VERSIONS.forEach(function (v) {
        var o = new Option(v[1] === "main" ? (french ? "main (à venir)" : "main (to come)") : v[1], v[0]);
        o.selected = v[0] === version;
        select.add(o);
    });
    select.addEventListener("change", function () { go(select.value); });
    right.insertBefore(select, right.firstChild);

    var main = document.querySelector("main");
    if (version === latest[0] || !main) return;
    var note = document.createElement("p"), link = document.createElement("a");
    var name = VERSIONS.filter(function (v) { return v[0] === version; })[0][1];
    note.setAttribute("role", "note");
    note.style.cssText = "margin-top: 1em; padding: 0.6em 1em; background: var(--quote-bg); border-left: 4px solid var(--links)";
    if (name === "main") {
        note.append(french ? "Cette page décrit la prochaine version de plenka, en cours de développement (la nightly). " : "This page describes the next version of plenka, still in development (the nightly). ");
    } else {
        note.append(french ? "Cette page décrit plenka " + name + ", une version précédente. " : "This page describes plenka " + name + ", an earlier version. ");
    }
    link.href = new URL(latest[0] + lang, root).href;
    link.textContent = french ? "Guide de la version publiée, " + latest[1] : "Guide of the published version, " + latest[1];
    link.addEventListener("click", function (e) { e.preventDefault(); go(latest[0]); });
    note.append(link);
    main.insertBefore(note, main.firstChild);
})();
