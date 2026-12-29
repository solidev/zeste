# book-d2

An [mdbook](https://rust-lang.github.io/mdBook/) preprocessor that draws
the [D2](https://d2lang.com) diagrams of a book when it is built:

- **one SVG per mdbook theme** (light, rust, coal, navy, ayu), each drawn
  with the D2 theme that fits it; the page shows the one of the theme the
  reader chose, by CSS alone;
- **drawn only when it changed**: each SVG is kept in a cache, named by a
  hash of what D2 is given and of the `d2` binary, so a build that changed
  no diagram runs no `d2`;
- **a diagram D2 refuses fails the build**, with the page, the line and
  D2's message; so does a block without a title (the images' text for
  those who cannot see them), or a `d2` that cannot be found.

It works with mdbook 0.5 (tested with 0.5.4) and 0.4 (tested with 0.4.43),
and D2 0.9 (its bundled layouts, `tala` included). It reads and writes
mdbook's JSON itself, without mdbook's crates: the book's chapters are
`items` from mdbook 0.5, `sections` before it, and a book with neither fails
the build rather than being left undrawn. It was written for
[zeste](https://github.com/solidev/zeste)'s book, and depends on nothing of
zeste's.

## Why not mdbook-d2

[mdbook-d2](https://github.com/danieleades/mdbook-d2) (0.3.10) draws each
diagram once, in one D2 theme (or a light and a dark one, switched by the
browser's `prefers-color-scheme`, not by the theme the reader chose in
the book), at every build: it keeps no cache. Its files are written into
`src/`, named by the chapter's number, and a diagram D2 refuses only
fails the build with `fail-on-error`. Its current versions are built on
mdbook 0.5's crates; the last one for mdbook 0.4 is 0.3.6.

## Writing a diagram

````markdown
```d2 title="A request, from the client to the database"
client -> server: GET /trains
server -> database: SELECT
```
````

The info string takes:

| Option | Meaning |
| --- | --- |
| `title="…"` | Required: the images' `alt`, and the figure's caption. |
| `layout=…` | This diagram's layout: `dagre`, `elk` or `tala`. |

The block becomes:

```html
<figure class="d2">
<a class="d2-light" href="d2/3f2a….svg"><img src="d2/3f2a….svg" alt="A request…" loading="lazy"></a>
<a class="d2-rust" href="d2/…">…</a>
…
<figcaption>A request, from the client to the database</figcaption>
</figure>
```

The source is given to D2 as it is written, with `style.fill:
transparent` after it, so that the diagram is drawn on the page's own
background. Run after mdbook's `links` (`after = ["links"]`), a block can
`{{#include}}` its source from a file, such as a diagram a tool writes.

## Installing

```sh
cargo install --path tools/book-d2     # or `cargo run -q -p book-d2 --` as the command
```

and D2 (<https://d2lang.com/tour/install>), on `PATH` or named by `d2`.

## Configuration

Every key is optional; these are the defaults.

```toml
[preprocessor.d2]
command = "book-d2"
after = ["links"]
renderers = ["html"]
d2 = "d2"                     # the binary: a path, or a name looked for on PATH
layout = "tala"               # dagre, elk or tala
pad = 20                      # pixels around a diagram
cache = "../target/book-d2"   # where the SVGs are kept, from the book's root
output-dir = "d2"             # the folder of src/ the cache is published as
class = "d2"                  # the figure's class
theme-class = "d2-"           # each drawing's class: this, then its theme's name
link = true                   # each drawing is a link to its SVG

[preprocessor.d2.themes]      # mdbook theme = D2 theme (`d2 themes` lists them)
light = 0                     # Neutral Default
rust = 105                    # Buttered Toast
coal = 200                    # Dark Mauve
navy = 200
ayu = 200
```

A book with themes of its own lists them in `themes`: one drawing is made
per theme listed (themes drawn with the same D2 theme share a file).

### The cache, and where the SVGs go

mdbook empties its build folder at every build (`serve` included), and
copies what `src/` holds into it. So the SVGs are kept in `cache`, out of
the sources, and `src/<output-dir>` is made a link to it at each build:
mdbook copies them as it copies an image. Add that link to `.gitignore`.
A file of the cache no page uses any more is removed after a build that
succeeded.

A drawing's file is named by a hash of this preprocessor's version, the
`d2` binary (its path, size and date: a new D2 draws everything again),
the layout, the D2 theme, the padding and the source.

## The CSS it needs

mdbook sets the reader's theme as a class of `<html>` (its "Auto" choice
too, in 0.5: it sets the light or the dark theme it stands for). Add this to the
book (`additional-css` of `[output.html]`), with the classes and themes
of the configuration:

```css
figure.d2 { margin: 1.5em 0; text-align: center; }
figure.d2 > .d2-light, figure.d2 > .d2-rust, figure.d2 > .d2-coal,
figure.d2 > .d2-navy, figure.d2 > .d2-ayu { display: none; }
html.light figure.d2 > .d2-light, html.rust figure.d2 > .d2-rust,
html.coal figure.d2 > .d2-coal, html.navy figure.d2 > .d2-navy,
html.ayu figure.d2 > .d2-ayu { display: inline-block; }
figure.d2 img { max-width: 100%; height: auto; }
figure.d2 figcaption { font-size: 0.9em; font-style: italic; }

/* On paper, the light drawing whatever the theme. */
@media print {
    html figure.d2 > * { display: none !important; }
    html figure.d2 > .d2-light, html figure.d2 > figcaption { display: block !important; }
}
```

The images are `loading="lazy"`: a browser does not fetch an image it
does not show, so a page loads one drawing per diagram, and the theme's
other drawings when the reader changes the theme.

## Testing

`cargo test -p book-d2`. The test that draws runs when `d2` is on `PATH`.
