# Tables in a text

An editor often puts a table in an article: prices, opening hours, a
comparison. Kept as HTML in the text, it is hard to change, to translate
and to check. [`Table`](api:zeste::table::Table) keeps it as JSON: its
rows, its header, its merged cells, each cell a text or a text per
language. It is not a database's table: nobody queries its cells.

It is zeste's feature `table`:

```toml
zeste = { version = "0.0.1", features = ["table"] }
```

## A first table

A table is a value in a [JSON column](fields.md#json). The articles of the
example site have several, by number, beside their text:

```rust
{{#include ../../../examples/site/src/models/article.rs:i18n}}
```

`Table<Lang>` has the application's
[languages](translated-fields.md). For a single language, write `Table`
alone: its cells are texts and nothing else.

This is one, as the API reads it and as the column holds it:

```json
{
  "head": 1,
  "columns": [{}, {"align": "right"}, {"align": "right", "width": 20}],
  "rows": [
    [{"fr": "Jour", "en": "Day"}, {"fr": "Horaires", "en": "Opening hours"}, ""],
    [{"fr": "Samedi", "en": "Saturday"}, "9:00", "18:00"]
  ],
  "merges": [{"row": 0, "col": 1, "rows": 1, "cols": 2}]
}
```

| Key | What it says |
| --- | --- |
| `rows` | the full grid, the only key required; a cell hidden by a merge is there, empty |
| `head` | how many of the first rows are the header: 0 (by default) to 3 |
| `columns` | for each column, `align` (`left`, `center`, `right`) and `width` (1 to 100, in hundredths of the table's); all the columns, or none |
| `merges` | the cells shown as one: the first, from 0, and how many rows and columns it covers |

A cell is a text, right in every language (`"9:00"`), or a text per
language. A language that is absent is *to be translated*; an empty text is
wanted so.

## It is always right

A `Table` is checked when it is read: a value of this type is never a
wrong table. An input refuses one with a sentence, at its key:

```json
{"tables": {"1": ["The first row has 3 cells, row 2 has 2."]}}
```

It refuses a row of another length, columns that are not as many as the
cells, a merge that leaves the grid or overlaps another, a text in a hidden
cell, a language the application has not, an unknown key. It also refuses a
merge that begins in the header and ends in the body: HTML cannot show it.
Only the first mistake is told.

[`zeste dbcheck`](../cli.md) reads the tables already stored, as it does
every `Json<T>` column, and says which are wrong.

How large a table may be is yours to say, in the
[input](../inputs.md):

```rust
{{#include ../../../crates/zeste/tests/tables.rs:limits}}
```

This check is the input's alone: if you lower a limit later, the tables
already written can still be read.

## Showing it

`table.html(lang)` gives the HTML, each text escaped: `<thead>` and
`<tbody>`, `scope`, `colspan` and `rowspan`. Alignments are the classes
`align-right` and `align-center`, for your stylesheet; there is no inline
style. A cell that is not translated shows the master language, as a
translated field does.

What a cell holds is yours: zeste only sees a text. To write it otherwise
(Markdown, a link), give a function to `html_with`:

```rust
{{#include ../../../examples/site/src/articles/mod.rs:cell}}
```

```rust
tables: tables.map(|table| table.html_with(lang, cell)).collect(),
```

> **What your function answers is written as it is.** Escape the text
> (`cell.escaped()`), or give it to a renderer that does.

In an askama template the result is already HTML: `{{ table|safe }}`.

To show only the beginning of a table, cut it first:
`table.cut_after(10)` keeps the header and ten rows of the body, and
shortens the merges that go further.

## Reading and changing its texts

```rust
for cell in table.texts(Lang::En) { /* cell.text, cell.row, cell.col */ }
for text in table.texts_mut() { *text = text.replace("old.jpg", "new.jpg"); }
let missing: Vec<(usize, usize)> = table.untranslated(Lang::En).collect();
```

- `texts(lang)`: what a reader of this language has, empty cells left out:
  to count the words, or to list the links.
- `texts_mut()`: every text of every language, a common one once.
- `untranslated(lang)`: the cells that have a text in another language and
  none in this one.

## Making one

From rows of texts, such as a spreadsheet's or an older format's:

```rust
let table: Table = Table::from_rows(rows)?.with_head(1)?;
```

`with_columns` and `with_merges` say the rest. Each step checks the table,
so give the header before the merges. For several languages, a cell is
`Cell::By(Texts::new().with(Lang::Fr, "Prix").with(Lang::En, "Price"))`.

## What it costs

A table is read with its row. 1,190 rows by 7 columns (335 kB) are read
and checked in 2 ms and written as HTML in 2.5 ms; but a list of a hundred
such articles would read and send 33 MB. Make the field
[`on_request`](../serializers.md#choosing-fields) in the serializer.
