// The French book: what mdbook writes itself, in English whatever the book's
// language. A text it does not know stays as it is.
(function () {
    "use strict";
    var texts = {
        "Toggle Table of Contents": "Afficher ou masquer le sommaire",
        "Table of contents": "Sommaire",
        "Change theme": "Changer de thème",
        "Themes": "Thèmes",
        "Search (`/`)": "Rechercher (`/`)",
        "Toggle Searchbar": "Afficher ou masquer la recherche",
        "Search this book ...": "Rechercher dans le guide…",
        "Print this book": "Imprimer le guide",
        "Git repository": "Dépôt Git",
        "Suggest an edit": "Proposer une correction",
        "Page navigation": "Navigation entre les pages",
        "Previous chapter": "Page précédente",
        "Next chapter": "Page suivante",
        "Copy to clipboard": "Copier"
    };
    ["title", "aria-label", "placeholder"].forEach(function (name) {
        document.querySelectorAll("[" + name + "]").forEach(function (el) {
            var text = texts[el.getAttribute(name)];
            if (text) el.setAttribute(name, text);
        });
    });

    var themes = { light: "Clair", rust: "Rouille", coal: "Charbon", navy: "Marine" };
    Object.keys(themes).forEach(function (id) {
        var el = document.getElementById("mdbook-theme-" + id);
        if (el) el.textContent = themes[id];
    });

    // The callouts: their icon, then their title.
    var callouts = { Warning: "Attention", Tip: "Astuce", Caution: "Danger" };
    document.querySelectorAll(".blockquote-tag-title").forEach(function (el) {
        var title = el.lastChild, text = title && callouts[title.textContent.trim()];
        if (text) title.textContent = text;
    });

    var help = document.getElementById("mdbook-help-popup");
    if (help) {
        help.innerHTML = '<h2 class="mdbook-help-title">Raccourcis clavier</h2><div>' +
            "<p><kbd>←</kbd> et <kbd>→</kbd> : page précédente, page suivante</p>" +
            "<p><kbd>S</kbd> ou <kbd>/</kbd> : rechercher dans le guide</p>" +
            "<p><kbd>?</kbd> : afficher cette aide</p>" +
            "<p><kbd>Échap</kbd> : la fermer</p></div>";
    }

    // Written again at each search, and at each copy.
    function follow(el, translate) {
        if (!el) return;
        new MutationObserver(function () {
            var text = translate(el.textContent);
            if (text !== el.textContent) el.textContent = text;
        }).observe(el, { childList: true });
    }
    follow(document.getElementById("mdbook-searchresults-header"), function (text) {
        return text
            .replace(/^No search results for '(.*)'\.$/, "Aucun résultat pour « $1 ».")
            .replace(/^1 search result for '(.*)':$/, "1 résultat pour « $1 » :")
            .replace(/^(\d+) search results for '(.*)':$/, "$1 résultats pour « $2 » :");
    });
    document.querySelectorAll(".clip-button .tooltiptext").forEach(function (el) {
        follow(el, function (text) {
            return text === "Copied!" ? "Copié" : text === "Clipboard error!" ? "La copie a échoué" : text;
        });
    });
})();
