# SEAM architecture

The SVG is the GitHub-friendly view; the HTML is an interactive standalone artifact. Download the HTML and open it locally. The JSON is the editable Archify source. The diagram describes the app implementation; it does not claim that every platform or capture case has passed live testing.

Rendered with [Archify 3.3.5](https://github.com/tt-a1i/archify/tree/694919b8b402137380e97b4f65f0f9ae244cf622) by the Archify project and its contributors, at pinned revision `694919b8b402137380e97b4f65f0f9ae244cf622`. The nine implementation paths were checked against SEAM commit `f1f0e2b0d030851380dc372faf62d3e1d1013fe7`. Archify and the bundled viewer assets retain their own licenses; see [archify-notices/](archify-notices/).

## Regenerate locally

With Node.js 18+ and a separate checkout of that pinned Archify revision:

```sh
node /path/to/archify/archify/bin/archify.mjs render architecture docs/architecture/seam-architecture.json docs/architecture/seam-architecture.html --repo-root .
node /path/to/archify/archify/bin/archify.mjs export-svg architecture docs/architecture/seam-architecture.json docs/architecture/seam-architecture.svg --theme light --repo-root .
node /path/to/archify/archify/bin/archify.mjs check docs/architecture/seam-architecture.html
```

No global plugin installation or remote analysis service is required. The source links in the interactive artifact open GitHub only when selected.