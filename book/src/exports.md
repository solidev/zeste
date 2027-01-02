# Exports: xlsx, CSV

Users often want a list as a spreadsheet: "give me the stations in
Excel". zeste can answer any list, or any single object, as an `xlsx`
workbook or a CSV file, with the same filters, search and ordering as
the JSON list.

In Django REST framework, this is the job of a renderer such as
`drf-excel`'s `XLSXRenderer` or `djangorestframework-csv`'s
`CSVRenderer`, chosen with `?format=` or the `Accept` header. zeste works
the same way from the client's side. On the server's side, an *export
serializer* says which columns a person sees, separately from the JSON
fields.

## Turning exports on

The formats are [plugins](plugins.md) of the application. The sample
installs both:

```rust
// sample/src/lib.rs
.with(
    zeste::export::Xlsx::new()
        .style("count", zeste::export::Style::new().number_format("0").bold()),
)
.with(zeste::api::export::Csv::excel())   // `;` and a byte-order mark: Excel in French
```

[`Xlsx`](api:zeste::export::Xlsx) needs the `xlsx` feature of the `zeste` crate. [`Csv`](api:zeste::api::export::Csv) is always
there. `Csv::new()` writes the standard CSV, with commas.
`Csv::excel()` writes `;` and a UTF-8 byte-order mark, which is what
Excel opens correctly in a French locale.

Once a format is installed, every resource can be exported. Nothing
else is needed for a first export.

## Asking for an export {#asking-for-one}

A client asks for a format with `?format=`:

```text
GET /stations?format=xlsx&ordering=code&fields=code,name,region_details
GET /stations/1?format=csv
```

The sample's stations as CSV (`book/queries-project/run.sh` asks its
server):

```text
GET /stations?format=csv&ordering=code&fields=code,name,region_details
{{#include ../queries-project/out/sample-export-csv.txt}}
```

```text
{{#include ../queries-project/out/sample-export.csv}}
```

The columns are those of the stations' export serializer, `StationXlsx`
([below](#the-columns-an-export-serializer)): its labels, and the
region's name through `region_details`. The sample's CSV is
`Csv::excel()`: semicolons, and a byte-order mark first, so that a
spreadsheet opens it in UTF-8.

Or with the `Accept` header, when there is no `?format=`:

```text
GET /stations
Accept: application/xlsx
```

`Accept` may name `application/xlsx` (what a real Django application's
front end sent), the registered
`application/vnd.openxmlformats-officedocument.spreadsheetml.sheet`, or
`text/csv`.

A `?format=` the application does not have (`?format=yaml`) answers 404,
as DRF does. `?format=json` is always known: the ordinary answer.

The answer is a file to download:

```text
Content-Disposition: attachment; filename="stations-2026-11-16.xlsx"
```

A list's file is named after the resource and the day. A single object's
file is named after the resource and the id (`stations-1.csv`).

### Which rows are exported

The rows are the list's: its filters, its search, its ordering, and only
the fields the request selects (`fields`, `omit`, `include`). The export
of `/stations?status=closed` holds the closed stations, as the JSON list
would.

Every row is exported, not only the first page. How many depends on the
format:

- **CSV is sent as its rows come** ([below](#streamed)): every row the
  request's filters keep, whatever their number. Nothing caps it unless
  the application says so (`Application::export_max_rows`).
- **xlsx is written whole**, then sent: a workbook is a zip whose index
  comes last, so it is held in memory. Its rows are capped by the
  resource's largest page size (50,000 by default; its `max_rows` for a
  list [without pagination](pagination.md#none); see
  [Pagination](pagination.md#exports)), whatever the list's pagination:
  one query from the start, without an offset or a cursor to follow. A
  list longer than that is a 400 that says so (how many rows, when the
  list counts them exactly).

Either format exports one page when the request asks for one: with a
`page_size` or a `limit`, the export holds that page only; with a
`page`, an `offset` or a `cursor` alone, it holds that page of the
largest size (`?page=2`: the rows after the first 50,000). Such an
export is written whole, as xlsx is.

### A large export: CSV, as its rows come {#streamed}

A CSV export of a list is never held whole. Its rows are read by a
cursor in the list's order ([`db.stream`](queries/running.md#stream)),
1,000 at a time; each batch is serialized (its nested fields and computed
fields loaded, one query each per batch, as a page's are), turned into
lines, and sent before the next is read. The answer has no length: it is
sent chunked. Two million rows take the memory of 1,000.

```text
GET /reservations?format=csv            → 200, text/csv, chunked
```

What changes for the client is only when the rows arrive. What changes
for the server:

- **No cap.** A CSV export of a list of any size answers; xlsx keeps its
  400. An application that wants a guard says it once:
  `Application::export_max_rows(1_000_000)`. The rows are then counted
  first, and an export beyond is a 400: `1250000 rows: more than an export
  answers (1000000). Filter it.`
- **An error in the middle** (the database gone) cannot change the
  status any more: the file ends there, and the log says why. An error
  before the first rows (a filter that does not parse, a rule that
  refuses) is an ordinary error's answer.
- **The columns are known from the first batch.** Without an export
  serializer, they are the fields of the first rows (every row has the
  same fields: the request selects them). An export serializer with
  columns made from the rows (`#[columns(..)]`) must see every row to
  name them: its export is written whole, and capped, as xlsx is.
- **A connection of the pool is held** while the rows are read: a pool
  of 10 serves 10 large exports at once.

One object's export (`/stations/1?format=csv`) is a single row, written
whole.

The [cache](cache.md) does not keep an export, and [`ETags`](api:zeste::cache::ETags) leaves it
alone.

## Choosing the columns: an export serializer {#the-columns-an-export-serializer}

Without an export serializer, an export has one column per field of the
answer, in the output's order, labelled by the field's name. That is
enough for a quick look, but a person reading a spreadsheet wants
labels in their language, widths, a date as a date, and sometimes one
column per value (a column per service).

An *export serializer* says this. It is a struct that derives [`Export`](api:derive@zeste::Export),
written from the output it exports (`of = StationOut`). Each field is
one column, or a group of columns:

```rust
// sample/crates/network/network-api/src/stations/exports.rs
use zeste::Export;
use zeste::api::export::{Cell, Column, Columns};

use super::serializers::StationOut;

#[derive(Export)]
#[export(of = StationOut, sheet = "Stations", name = "stations")]
pub struct StationXlsx {
    #[column(label = "Code", width = 8)]
    pub code: Column,
    #[column(label = "Nom", width = 24)]
    pub name: Column,
    #[column(label = "Ville")]
    pub city: Column,
    /// Through a nested output: a column only when it is asked for.
    #[column(label = "Région", from = region_details.name)]
    pub region: Column,
    #[column(label = "Ouverte le")]
    pub opened: Column,
    #[column(label = "Quais", style = "count")]
    pub platforms: Column,
    #[column(label = "Photo")]
    pub photo: Column,
    /// A function of the typed output.
    #[column(label = "Position", with = position, needs(position))]
    pub position: Column,
    /// A column per service, made from the rows.
    #[columns(with = services, needs(services))]
    pub services: Columns,
}

fn position(station: &StationOut) -> Option<String> {
    let point = station.position.flatten()?;
    Some(format!("{:.4}, {:.4}", point.lat, point.lng))
}

fn services(station: &StationOut) -> Vec<(String, String, Cell)> {
    station
        .services
        .iter()
        .flatten()
        .map(|s| (format!("service_{s}"), s.to_uppercase(), Cell::from("x")))
        .collect()
}
```

The resource lists its export serializers:

```rust
// sample/crates/network/network-api/src/stations/views.rs
#[resource(model = Station, /* … */ exports(StationXlsx, StationShortXlsx))]
pub struct StationResource;
```

The same export serializer is used for every format: xlsx and CSV get
the same columns.

### Where a column's value comes from

There are three kinds of columns:

- **A field of the answer.** By default, a column reads the field of
  the same name (`code` reads `code`). `from = a.b` reads another field,
  or a field inside a nested output: `from = region_details.name` reads
  the region's name.
- **A function.** `with = f` calls `f(&StationOut)` on each row. It
  returns any value that converts into a cell (see below).
- **A group of columns.** `#[columns(with = f)]` makes columns from the
  rows. `f` returns `(key, label, value)` triples. There is one column
  per key, in the order the keys first appear. This is how you get a
  column per service, or a price per period.

The names in `from` and `needs` are checked against the output when the
application compiles: a misspelt field is a compile error.

### A column is left out when its field is not selected

The client still chooses the fields with `?fields=`. A column whose
field the request does not select is left out of the sheet:

- A `from` column, or a column without `from`, needs the first field of
  its path. The "Région" column is there only when the request selects
  `region_details`.
- A `with` column, or a group of columns, needs the fields named in
  `needs(..)`. Without `needs`, it is always there.

### Cells

A value read from the answer becomes a typed cell:

- a number is a number;
- a date (`2026-11-16`) is a date, and a date and time is a date and
  time;
- a time of day (`14:30:00`) is a time; an interval (`PT2H30M`) a
  duration, shown `[h]:mm:ss` (in CSV, the text the answer has);
- a file (`{url, name}`) is a link;
- a list of values is one text, `a, b`;
- `null` is an empty cell.

A `with` function may return a text, a number, a boolean, a date, an
`Option` of one, `Cell::link(url, text)`, or `Cell::Formula(..)` (a
formula without its `=`).

### Several exports for one resource

A resource can list several export serializers. The first one is the
default. A client chooses another by its `name`:

```rust
// sample/crates/network/network-api/src/stations/exports.rs
/// A short one: `?export=short`.
#[derive(Export)]
#[export(of = StationOut, sheet = "Stations", name = "short")]
pub struct StationShortXlsx {
    #[column(label = "Code")]
    pub code: Column,
    #[column(label = "Nom")]
    pub name: Column,
}
```

```text
GET /stations?format=xlsx&export=short
```

An unknown export name is a 400 (`No export named …`).

## Styles {#styles}

The xlsx format has named styles. A column names its cells' style with
`style = "…"` and its header's style with `header_style = "…"`. The
styles themselves are defined once, on the `Xlsx` plugin:

```rust
use zeste::export::Style;

zeste::export::Xlsx::new()
    .style("count", Style::new().number_format("0").bold())
    .style("header", Style::new().bold().background(0x02B5B1).color(0xFFFFFF))
    .date_formats("dd/mm/yyyy", "dd/mm/yyyy hh:mm")
```

A header without its own style uses the style named `header`. By
default, it is bold, on a light grey background, with a border.
Defining `header` again, as above, changes every header. `footer` is the
style of a sheet's [totals](#workbook), bold by default.

`date_formats` sets how dates and date-times are shown. The default is
`yyyy-mm-dd` and `yyyy-mm-dd hh:mm:ss`.

In every workbook, the header row is frozen and has filters. The
workbook is written row by row, so a large export does not hold the
whole sheet twice in memory.

CSV has no styles: the style names are ignored there.

## A workbook of several sheets, in a job {#workbook}

`?format=xlsx` answers a list as one sheet. A file that no list is, such
as the month's accounts with the sales on one sheet and the refunds on
another, is made by your own code, in a [job](jobs.md) or an action.

Write each sheet as a [`Sheet`](api:zeste::api::export::Sheet): its name,
its columns, its rows of [cells](#cells), and, when it has totals, its
`footer`:

```rust
// sample/tests/workbook.rs
/// What was sold, and its total below.
fn sales() -> Sheet {
    let column = |label: &str, width: f64, style: Option<&str>| SheetColumn {
        label: label.to_owned(),
        width: Some(width),
        style: style.map(str::to_owned),
        ..SheetColumn::default()
    };
    let sold = [(date(2026, 12, 1), 1250.5), (date(2026, 12, 2), 980.0)];
    Sheet {
        name: "Sales".to_owned(),
        columns: vec![
            column("Day", 12.0, None),
            column("Amount", 14.0, Some("money")),
        ],
        rows: sold
            .iter()
            .map(|(day, amount)| vec![Cell::Date(*day), Cell::Number(*amount)])
            .collect(),
        footer: vec![
            Cell::from("Total"),
            Cell::Number(sold.iter().map(|(_, amount)| amount).sum()),
        ],
    }
}
```

Then [`Xlsx::workbook`](api:zeste::export::Xlsx::workbook) gives the bytes
of the file, here kept in the [storage](files.md):

```rust
// sample/tests/workbook.rs
#[derive(Debug, Serialize, Deserialize)]
struct MonthlyAccounts {
    month: String,
}

impl Job for MonthlyAccounts {
    const NAME: &'static str = "accounts.monthly";

    async fn run(self, ctx: &JobCtx) -> Result<(), JobError> {
        let storage = ctx
            .service::<Storage>()
            .ok_or_else(|| JobError::fatal("no storage"))?;
        let bytes = Xlsx::new()
            .style("money", Style::new().number_format("#,##0.00"))
            .workbook(&[sales(), refunds()])?;
        let key = format!("accounts/{}.xlsx", self.month);
        storage.put(&key, &bytes).await?;
        Ok(())
    }
}
```

- **The sheets** are in the order given, each with its header frozen and
  filtered. Two sheets of one name are an error, and so is a workbook
  without a sheet. Excel cuts a name at 31 characters and reads it without
  case: `Bills` and `bills` are one.
- **The footer** is a row apart, one line below the others, so that
  sorting or filtering the rows leaves it where it is. Your code computes
  it; zeste adds nothing up. It is in the style `footer`, and a number in
  it takes the number format of its column. An empty `footer` writes
  nothing, and CSV, which holds rows alone, leaves it out.
- **The styles** are those of the `Xlsx` value that writes, not those of
  the plugin. To share them, make the value in a function of yours
  (`fn spreadsheets() -> Xlsx`), and give it to the application too:
  `.with(spreadsheets())`.

An action answers such a file with
[`Download::bytes`](api:zeste::api::Download::bytes).

## A format of your own {#a-format-of-ones-own}

A format is a type that implements [`zeste::api::export::Format`]. It
gives its name (the value of `?format=`), the media types `Accept` may
name, its `Content-Type`, its file extension, and a `write` function
that turns a [`Sheet`](api:zeste::api::export::Sheet) (columns, rows of cells, and a `footer` it may write) into bytes. A plugin
installs it with `Setup::format`.

A format that can be sent before its end also gives a
[`StreamWriter`](api:zeste::api::export::StreamWriter) from
[`Format::stream`](api:zeste::api::export::Format::stream): its `header`,
then the `rows` of each batch, then its `end`, each giving the bytes to
send. A list exported in it is then [streamed](#streamed). CSV does;
xlsx does not (`None`, the default).

The OpenAPI document then gives every read operation the `format` and
`export` parameters, and lists the formats' media types among its
answers.

## Reference

### `#[export(..)]`

| Key | Meaning |
| --- | --- |
| `of = Out` | The output it exports. Required. |
| `name = "…"` | Its name for `?export=`. By default, the struct's name. |
| `sheet = "…"` | The sheet's name. By default, the struct's name. Excel keeps 31 characters, and replaces `[]:*?/\`. |
| `style = "…"` | The default style of its columns. |
| `header_style = "…"` | The default style of its headers. |

### `#[column(..)]` and `#[columns(..)]`

A field of an export serializer is a `Column` with `#[column(..)]`, or
[`Columns`](api:zeste::api::export::Columns) with `#[columns(..)]`.

| Key | Meaning |
| --- | --- |
| `label = "…"` | The header. By default, the field's name. |
| `key = "…"` | The column's key. By default, the field's name. |
| `from = a.b` | The answer's value at that path, by the output's names. By default, the field of the same name. Not with `with`. |
| `with = f` | `f(&Out)`, any value `Into<Cell>`. On `#[columns]`: required, and `f` returns `Vec<(key, label, Cell)>`. |
| `needs(a, b)` | The column is left out when one of these fields is not selected. A `from` column needs its first field anyway. |
| `width = N` | The width, in characters. |
| `style = "…"`, `header_style = "…"` | The styles of its cells and of its header. |

### `Style`

[`Style::new()`](api:zeste::export::Style::new), then any of: [`.bold()`](api:zeste::export::Style::bold), [`.italic()`](api:zeste::export::Style::italic), [`.size(points)`](api:zeste::export::Style::size),
[`.color(0xRRGGBB)`](api:zeste::export::Style::color), [`.background(0xRRGGBB)`](api:zeste::export::Style::background), [`.align(Align::…)`](api:zeste::export::Style::align),
[`.wrap()`](api:zeste::export::Style::wrap), [`.border()`](api:zeste::export::Style::border), [`.number_format("0.00")`](api:zeste::export::Style::number_format).

### Formats

| Format | `?format=` | `Accept` | Feature |
| --- | --- | --- | --- |
| [`zeste::export::Xlsx`] | `xlsx` | `application/xlsx`, `application/vnd.openxmlformats-officedocument.spreadsheetml.sheet` | `xlsx` |
| [`zeste::api::export::Csv`] | `csv` | `text/csv` | always |

### Query parameters

| Parameter | Meaning |
| --- | --- |
| `format` | The format's name. |
| `export` | The export serializer's name; the first by default. |

### Limits

| | CSV of a list | xlsx, one page, one object |
| --- | --- | --- |
| Sent | as its rows come, chunked | whole |
| Rows | every one; `Application::export_max_rows(n)` caps them (counted first) | the resource's largest page, or its `max_rows` |
| Beyond | a 400 (with `export_max_rows`) | a 400 |

Neither name may be used by a filter or a typed parameter.
