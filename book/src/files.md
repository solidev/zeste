# Files

Many applications store files: a station's photo, a PDF attached to a
contract, a spreadsheet an export made. In zeste this is three pieces:

- **a column**, of type `File`, which holds the file's *key* (its name in
  the storage);
- **an input field**, of type [`Upload`](api:zeste::api::files::Upload), which reads a file a client sends;
- **a storage**, the `storage` plugin, which says where the files are:
  a folder on the disk, or an S3 bucket.

> **Coming from Django:** the column is a `FileField`, the storage is
> `DEFAULT_FILE_STORAGE` (or `STORAGES["default"]`) with
> `django-storages` for S3, and `ZESTE_MEDIA_URL` is `MEDIA_URL`. zeste
> stores the key as Django does, so a database Django wrote is read as
> it is.

## Setting it up {#the-storage}

Turn on the Cargo feature `storage`, or `storage-s3` for S3:

```toml
# Cargo.toml of the application
zeste = { version = "…", features = ["storage-s3"] }
```

Give the plugin to the application, in `app()`:

```rust
// sample/src/lib.rs
        .with(
            zeste::storage::Storage::from_env()
                .expect("ZESTE_STORAGE")
                // (the railway also makes resized copies of its images: see Images)
                .sizes(zeste::images::Sizes::new()),
        )
```

`Storage::from_env()` reads these environment variables:

| Variable | What it says |
| --- | --- |
| `ZESTE_STORAGE` | where the files are: `file:///srv/media` (a folder), or `s3://bucket/prefix`. `./media` when unset |
| `ZESTE_MEDIA_URL` | the public address the files are served at, such as `https://files.example.org/media/` |
| `ZESTE_STORAGE_ACCEL` | an nginx internal location for downloads: see [Letting nginx send the file](#letting-nginx-send-the-file) |
| `ZESTE_STORAGE_PRIVATE` | folders whose files are private, `exports,documents`: see [Private files](#private-files) |
| `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_REGION` | the S3 credentials, for an `s3://` storage |
| `AWS_ENDPOINT`, `AWS_ALLOW_HTTP` | for a server that speaks S3 but is not Amazon's (MinIO, RustFS…) |

With nothing set, the files go to `./media` and the application serves
them at `/media/<key>`, which is what you want in development. That folder
is where the program was started: the first file written says which, as a
warning, so that a command run from elsewhere does not write apart in
silence.

```text
WARN zeste::storage: ZESTE_STORAGE is not set: files are written in /srv/library/media
```

### Making the bucket: `storage-init` {#storage-init}

A new S3 server, in development or in a CI, has no bucket yet:

```bash
zeste storage-init
```

```text
made the bucket library
```

It asks for the bucket of `ZESTE_STORAGE` with the application's own
credentials, in `AWS_REGION`, and says so when it is there already. Its
rights (who reads it) are the server's defaults, private on S3.
`Storage::init()` does the same from code, and answers a
[`Place`](api:zeste::storage::Place).

## A file column {#the-column}

A model's file is a column of type [`zeste::db::types::File`]:

```rust
// sample/crates/network/network-models/src/station.rs
pub struct Station {
    // …
    /// A photo of the station: its key in the storage.
    #[column(max_length = 500)]
    pub photo: Option<zeste::db::types::File>,
}
```

In the database it is a `varchar` that holds the file's key, such as
`2c/03a1…/Gare_de_Lyon.png`: this is what Django's `FileField` holds. An
empty key means "no file", as Django writes it.

In an answer, the serializer sends a file as an object, or `null` when
there is none:

```rust
// sample/crates/network/network-api/src/stations/serializers.rs
    /// `{url, name, size}`, or null.
    pub photo: Option<Option<zeste::db::types::File>>,
```

```text
GET /stations/1?fields=id,photo
```

```json
{"id": 1, "photo": {"url": "/media/2c/03a1…/Gare_de_Lyon.png", "name": "Gare_de_Lyon.png", "size": 1024}}
```

The URL and the size come from the storage. The size is asked of the
storage once, then remembered, since a key's content never changes. In
a list, the sizes the storage does not know yet are asked for together,
then the page is written. Without a storage plugin, `url` and `size` are
`null`.

## Receiving a file {#a-file-sent}

An input field of type `Upload` reads a file sent by a client:

```rust
// sample/crates/network/network-api/src/stations/serializers.rs
pub struct StationIn {
    // …
    /// Sent in a form, or in JSON as `{name, type, content}` (base64);
    /// null removes it.
    pub photo: Option<Option<zeste::api::files::Upload>>,
}
```

The double `Option` follows the usual rule of inputs: the outer one is
"was the field sent?", the inner one is "is it null?". Sending `null`
removes the file from the row.

A client can send the file in two ways.

**As a form** (`multipart/form-data`), as a browser does. The file is a
part, and the other fields are text parts:

```text
PATCH /stations/2
Content-Type: multipart/form-data; boundary=…

platforms=7, opened=(empty), photo=plan.pdf (application/pdf)
```

```json
{"id": 2, "platforms": 7, "opened": null, "photo": {"url": "/media/…/plan.pdf", "name": "plan.pdf", "size": 8}, …}
```

In a form every value is text, so zeste reads a text as JSON for a field
that is not a string: `7` becomes a number, `true` a boolean. An empty
text is `null` for a field that can be null. A text that is not a valid
value is an error on its field, as in JSON. A name sent several times is
a list (`images=1&images=2`, DRF's way); a list field also reads one text
as a list: `[1, 2]`, `1,2`, or `1` alone. The keys of a many-to-many are
read this way before zeste asks the database whether they exist, so a
wrong text is an error on its field, never a 500. Both web frameworks
(actix-web and axum) read forms with the same code.

**As a form without files** (`application/x-www-form-urlencoded`, DRF's
`FormParser`): the same fields, read the same way, the files apart.

**As JSON**, with the content in base64:

```json
{"photo": {"name": "plan.pdf", "type": "application/pdf", "content": "JVBERi0xLjQ="}}
```

`type` is optional. A `content` that is not base64 is a 400.

### Where the file is stored

The file's key is the SHA-1 of its content, then its name:
`<sha1[..2]>/<sha1[2..]>/<name>`. This is Django's layout without its
folder. The name is cleaned: its path is dropped, and characters that a
URL or a path would read wrongly become `_` (`../Gare de Lyon.png`
becomes `Gare_de_Lyon.png`). The same content sent twice is stored once.

To store a field's files in a folder, as Django's `upload_to` does, give
the field a `folder`:

```rust
// sample/crates/network/network-api/src/images.rs
    #[input(folder = "images")]
    pub file: Option<zeste::api::files::Upload>,
```

The key is then `images/<sha1[..2]>/<sha1[2..]>/<name>`. The folder is
applied when the input is read, before the file is stored: a hook would
come too late to change it.

### When the file is stored

The pipeline stores the file once the input is valid, before the write
that names it. If that write then fails, the file stays in the storage.
It is in no one's way (its key is unique), and `storage-orphans` lists
such files (see [Files no row names](#files-no-row-names)).

A request body is read up to `ZESTE_BODY_LIMIT` bytes (32 MiB by
default), files included; a resource that takes larger files says its
own limit for its writes, `#[resource(.., body_limit = "256 MiB")]`
([Limits](limits.md#a-body-larger-than-most)). A file sent to an application without a
storage plugin is a 500.

## Where the files are served from

How a client gets a file depends on the storage, and on
`ZESTE_MEDIA_URL`:

- **With `ZESTE_MEDIA_URL`**, a file's URL is that address then its key.
  Something else serves the files: nginx, a CDN, a public bucket.
- **A folder, without `ZESTE_MEDIA_URL`**: the application serves the
  files itself at `/media/<key>`. Every file served there is public, as
  Django's `MEDIA_URL` is, and is sent with a cache of a year (its key
  never changes content).
- **An S3 bucket, without `ZESTE_MEDIA_URL`**: a file's URL is a signed
  address that expires after an hour (`Storage::expiry` changes it). A
  private bucket stays private.

> **Coming from Django:** a private S3 bucket with signed URLs is
> `django-storages`' `AWS_QUERYSTRING_AUTH = True`.

### Sent as it is read: ranges, `ETag`, 304 {#ranges}

What the application sends itself (the `/media/…` route, a
[download](#a-file-the-application-makes)) is streamed from the storage,
never held whole: a 2 GB video takes no more memory than a thumbnail.
Every such answer has:

- `Content-Length`, `Accept-Ranges: bytes`, `Last-Modified` (the
  storage's date of the file);
- an `ETag`: the content's SHA-1, which an upload's key already holds
  (`stations/9f/3c…/plan.pdf` is `"9f3c…"`), strong since a key's
  content never changes; for a key named otherwise, the storage's own tag.

And the request is honored as a browser or a video player sends it:

| The request sends | The answer |
| --- | --- |
| `Range: bytes=0-65535`, `bytes=1000-`, `bytes=-500` | `206 Partial Content`, those bytes, `Content-Range: bytes 0-65535/1048576` |
| a range outside the file (`bytes=5000-` of 1,000 bytes) | `416`, `Content-Range: bytes */1000` |
| several ranges (`bytes=0-1,5-6`), or what is not a range | the whole file, `200` (as many servers do) |
| `If-Range` with an old tag or date, and a `Range` | the whole file: the client's copy changed |
| `If-None-Match` with the file's tag (or `*`) | `304 Not Modified`, no body |
| `If-Modified-Since` not before the file's date (no `If-None-Match`) | `304` |

```text
GET /media/stations/9f/3c…/plan.pdf
Range: bytes=0-3
→ 206  Content-Range: bytes 0-3/1048576  Content-Length: 4  ETag: "9f3c…"
```

`Storage::download(key, name, attachment)` has no request: it sends the
whole file. A route that has the request uses
[`download_for(&call.request, key, name, attachment)`](api:zeste::storage::Storage::download_for),
which honors its `Range` and its conditions as the `/media` route does.
A resized copy of an image ([Images](images.md)) is made when it is
asked for, and sent whole.

> **Coming from Django:** `FileResponse` streams a file, and Django's
> static server answers `Range` only with `django.views.static.serve`'s
> help; in production nginx does it. zeste does it in the application, so
> that a private file (checked by a route) gets ranges too.

### Private files {#private-files}

A file under `/media` is public: anyone with its address reads it, and
caches keep it a year. That suits the photos and images an answer shows.
It does not suit a bill the application made, or a document a user sent.
Put those in a folder of their own, and make it private:

```rust
zeste::storage::Storage::from_env()?.private("exports").private("documents")
// or ZESTE_STORAGE_PRIVATE=exports,documents
```

```rust
#[input(folder = "documents")]
pub id_card: Option<Upload>,                       // stored in documents/…
storage.store(Some("exports"), "bill.pdf", bytes) // stored in exports/…
```

The files of a private folder are not served at `/media` (a 404), and an
answer gives them no address: `{"url": null, "name": "bill.pdf", "size":
4}`. An action that has checked who asks answers them with `download`
([below](#a-file-the-application-makes)).

With `ZESTE_MEDIA_URL`, another server serves the files: zeste cannot stop
it, so keep the private folders out of the location it serves (or the
bucket it makes public). With a private S3 bucket and no
`ZESTE_MEDIA_URL`, the addresses are signed and expire; a private folder
there has no address at all.

You can set all of this in code instead of the environment:

```rust
zeste::storage::Storage::local("/srv/media")?      // a folder
    .base_url("https://files.example.org/media/") // the public address
// or
zeste::storage::Storage::s3("bucket", "prefix")?  // a bucket (feature storage-s3)
    .serve("/media")                              // served by the application
```

The storage goes through the `object_store` crate: Google Cloud Storage
and Azure would be one more feature of that crate.

`/ready` checks that the storage answers ([Health](health.md)).

### Signed links: a file for a while, without credentials {#signed-links}

A buyer's ebook, a user's own document, a report mailed to its reader:
the file is private, and the request that opens it carries no token (a
browser follows a link, a mail client too). The application checks who
may have the file once, when it makes the link, and the link then works
alone until it expires, as a presigned S3 address:

```rust
// sample/tests/plugins/storage.rs
let storage = Storage::local(&folder)?
    .private("books")
    .signing_key("a test key that is long enough to sign links");
// or ZESTE_STORAGE_SIGNING_KEY

// in an action that has checked the buyer has the book:
let link = storage.signed_url(&book.0, "Mon livre.epub", true, Duration::from_secs(3600))?;
// "/download/books/9f/3c…/ebook.epub?name=Mon%20livre.epub&exp=1765400000&sig=4b1e…"
```

- The link is served at `/download/<key>` (`.signed_path("/files")`
  says another), as a [download](#ranges): ranges, `ETag`, `304`, the
  name given, `attachment` (saved) or not (`inline`, shown).
- `sig` is the HMAC-SHA256 of the key, the name, the attachment flag and
  the expiry, by the storage's signing key: a link changed in any part,
  or expired, is a 404 (an expired link says no more than a wrong one).
- The link is a bearer's: whoever has it has the file until it expires.
  Give it a short life (minutes for a page's button, hours for a mail),
  and make it only after the rights are checked.
- Without a signing key, `signed_url` is an error and no route is
  served. The key is a secret of at least 32 bytes, the same in every
  process; a new key breaks the links made before it.

> **Coming from Django:** `django.core.signing` with a view of your own,
> or django-storages' presigned URLs (S3 only). zeste's work on any
> storage, private folders included.

## A file the application makes {#a-file-the-application-makes}

An action can make a file (a workbook, a printable PDF) and keep it. The
plugin is also a service, which stores it under the same kind of key as
an upload, and gives back a `File` to keep in a row of your own:

```rust
let storage = ctx.service::<zeste::storage::Storage>().unwrap();
let file = storage.store(Some("exports"), "distances.xlsx", bytes).await?;
// file.0 is "exports/<sha1[..2]>/<sha1[2..]>/distances.xlsx"
```

Later, an action answers it: a `Download::stored(key)` checked by the
action's rules and mode like any of its answers (a user's own file, an
object's export), with its ranges and `304`s ([Actions: a
file](actions.md#a-file)):

```rust
#[action(GET, file = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")]
pub async fn workbook(export: Export) -> Result<Download, ApiError> {
    Ok(Download::stored(export.file.0).named("distances.xlsx").attachment())
}
```

The answer has the type the action says (else its name's) and a
`Content-Disposition`: `attachment` with `.attachment()` (the browser
saves the file), `inline` otherwise (the browser shows it). A key that
is not stored is a 404, said in the request's language (`Pas trouvé.`),
as the storage's own routes (`.serve(..)`, signed links) say it. The
file is [streamed](#ranges), with its `ETag`, ranges and `304`s. A route
outside the API (a plugin's, a link with a code) has
`storage.download_for(&call.request, &file.0, "distances.xlsx", true)`,
which answers the same, its 404 in English: check the key first, or
answer `call.error(&ApiError::NotFound)`.

**How long a browser keeps it.** A file an action answers has no
`Cache-Control` unless it says one:
`.cache(Cache::private(Duration::from_secs(3600)))` (the user's browser
only: a file behind a sign-in), `Cache::public(..)` (proxies too),
`.immutable()` (never asked again while kept: a URL that changes with the
file), `Cache::no_store()`. Its `304`s and `206`s say it too. The
application gives a default to every file that says none:
`Application::download_cache(Cache::private(Duration::from_secs(300)))`.
`.header(name, value)` adds another header (`X-Robots-Tag`,
`Content-Language`); the headers zeste writes (the type, the length, the
range, `ETag`, `Last-Modified`, `Content-Disposition`, `Cache-Control`)
are not replaced by it: zeste's wins, and a debug build says so in its
log.

### Letting nginx send the file

By default the application reads the file and sends it, as it is read. Behind nginx, you can let nginx do it.
Call `.accel_redirect("protected")` on the storage (or set
`ZESTE_STORAGE_ACCEL=protected`). The answer then has no body, and a
header `X-Accel-Redirect: /protected/<key>`. nginx sends the file from an
`internal` location:

```nginx
location /protected/ { internal; alias /srv/media/; }
```

The application checks who may have the file, and nginx sends it.

### Using the storage from code

The [`Storage`](api:zeste::storage::Storage) service also has `put(key, bytes)`, `get(key)` (`None`
when there is no such file), `delete(key)` and `keys(prefix)`. A large
file is read in pieces with `stream(key)` (its bytes as they come, never
held whole) or `get_range(key, 0..65_536)` (a part of it: the pages of a
PDF one by one).

## Files no row names

```bash
cargo run -p sample -- storage-orphans --column network_station.photo --column network_image.file
```

```text
{{#include ../queries-project/out/cmd-storage-orphans.txt}}
```

`storage-orphans` lists the stored files that no row of these columns
names, one key per line, then their number on the standard error (none
here, on the sample's data): files of writes that failed, or of rows that were deleted. It
only lists them; it deletes nothing. Name every column that holds files,
or the files of the others will be listed too. Resized copies of images
are left out.

## Images

Reading an image's width and height when it is uploaded, galleries and
logos, and resized copies are in [Images](images.md).

## Uploads streamed {#uploads-streamed}

An input's `Upload` field is read whole, with the rest of the body
(under its limit): fine for a photo, not for a scan of 800 MB. An
action that takes large files reads its body **as it comes**, with an
argument `Uploads`: the parts one by one, each part's bytes as they
arrive, written where they go without the body ever being in memory:

```rust
#[action(POST, path = "scans", body_limit = "2 GiB", parts(scans = "files"))]
async fn scans(project: Project, mut uploads: Uploads) -> Result<Vec<String>, ApiError> {
    let mut names = Vec::new();
    while let Some(part) = uploads.next().await? {
        let name = part.safe_file_name().ok_or(ApiError::NotFound)?;
        part.save_to(project.scans_dir().join(&name)).await?;
        names.push(name);
    }
    Ok(names)
}
```

- The adapters leave such an action's body unread: its rules, its mode,
  its parameters and its object are checked first. A request its rules
  refuse is answered at once, none of its body read.
- `uploads.next().await?` is the next [`Part`](api:zeste::api::Part):
  `name()` (its name in the form), `file_name()` (as the client sent it),
  `safe_file_name()` (without a path, as an upload's key has it),
  `content_type()`; then its bytes, once: `chunk().await?` piece by
  piece, `text().await?` for a small text field, `save_to(path)` to a
  file (under a temporary name beside it, renamed at the end, removed on
  an error), or `save(&storage, key)` to the storage ([below](#saved-in-the-storage)).
  Each gives back what it wrote, its size and SHA-1 ([`Saved`](api:zeste::api::uploads::Saved)).
- The body is counted as it is read, against the action's `body_limit`
  (else `ZESTE_BODY_LIMIT`): past it, a `413`, the part being written
  removed. A body that is not a form is a `400`.
- `parts(..)` names the form's parts, by kind (`"file"`, `"files"`,
  `"text"`, `"texts"`), for the OpenAPI document; `parts(*)` takes any.
  It is required: an action that reads `Uploads` without it does not
  compile. `Uploads` and `#[body]` do not go together, nor `Uploads` and
  a `GET`.

In tests, the client sends a `Multipart` form whole; the action reads it
the same way.

### Saved in the storage {#saved-in-the-storage}

`part.save(storage, key)` writes a part to the application's storage as
it comes: a multipart upload of a few MiB at a time on S3, a temporary
file on a disk, the file there under its key only once whole, nothing
left of it on an error (a client gone, a `413`). The key is yours (a
content's hash cannot name a file not read yet); the SHA-1 is given back
after. A reservation's scans, in the sample:

```rust
// sample/crates/booking/booking-api/src/reservations/uploads.rs
{{#include ../../sample/crates/booking/booking-api/src/reservations/uploads.rs:scans}}
```

`storage` is the storage plugin's [`Files`](api:zeste::api::files::Files)
service (`ctx.service::<FilesService>()`), or the
[`Storage`](api:zeste::storage::Storage) itself, whose
[`put_stream(key, pieces)`](api:zeste::storage::Storage::put_stream)
stores any stream of bytes the same way.

> **Coming from Django:** `request.upload_handlers` and
> `TemporaryFileUploadHandler` (`FILE_UPLOAD_MAX_MEMORY_SIZE`): Django
> writes a large upload to a temporary file before the view runs. zeste
> leaves it to the action, after its rules: the action writes it where
> it goes, once.

## Reference

### `Storage`

| Method | What it does |
| --- | --- |
| [`Storage::from_env()`](api:zeste::storage::Storage::from_env) | from `ZESTE_STORAGE`, `ZESTE_MEDIA_URL`, `ZESTE_STORAGE_ACCEL`, `ZESTE_STORAGE_PRIVATE` |
| [`Storage::local(folder)`](api:zeste::storage::Storage::local) | files in a folder, created if needed |
| [`Storage::s3(bucket, prefix)`](api:zeste::storage::Storage::s3) | files in a bucket, with the `AWS_*` variables (feature `storage-s3`) |
| [`init()`](api:zeste::storage::Storage::init) | makes the bucket when it is not there ([`storage-init`](#storage-init)) |
| [`.base_url(url)`](api:zeste::storage::Storage::base_url) | the public address the keys are below |
| [`.serve(path)`](api:zeste::storage::Storage::serve) | the application serves the files at `path/<key>`; and gives them that address when there is no `base_url` |
| [`.expiry(duration)`](api:zeste::storage::Storage::expiry) | how long a signed address is valid (an hour) |
| [`.accel_redirect(path)`](api:zeste::storage::Storage::accel_redirect) | downloads are handed to nginx |
| [`.private(folder)`](api:zeste::storage::Storage::private) | the folder's files are not served at `/media` and get no address in an answer: only `download` answers them |
| [`is_private(key)`](api:zeste::storage::Storage::is_private) | is the key in a private folder? |
| [`.sizes(Sizes)`](api:zeste::storage::Storage::sizes) | resized copies of the images ([Images](images.md)), or another plugin's [`Copies`](api:zeste::storage::Copies) |
| [`store(folder, name, bytes)`](api:zeste::storage::Storage::store) | stores a file the application made; gives its `File` |
| [`download(key, filename, attachment)`](api:zeste::storage::Storage::download) | answers a stored file as a download, streamed |
| [`download_for(request, key, filename, attachment)`](api:zeste::storage::Storage::download_for) | the same, the request's `Range`, `If-None-Match`, `If-Modified-Since` honored |
| [`signed_url(key, filename, attachment, ttl)`](api:zeste::storage::Storage::signed_url) | a link to the file that works without credentials for `ttl` ([Signed links](#signed-links)); `.signing_key(..)`, `.signed_path(..)` |
| [`stream(key)`](api:zeste::storage::Storage::stream), [`get_range(key, range)`](api:zeste::storage::Storage::get_range) | a file in pieces, a part of it |
| [`put_stream(key, pieces)`](api:zeste::storage::Storage::put_stream) | stores bytes as they come (an upload, `Part::save`), never held whole; their size and SHA-1 |
| [`put`](api:zeste::storage::Storage::put), [`get`](api:zeste::storage::Storage::get), [`delete`](api:zeste::storage::Storage::delete), [`keys`](api:zeste::storage::Storage::keys) | the files, by their keys |

### Tested against a real application

Against the 5,907 documents of a real Django application, read as `File`
columns from the folder Django stored them in, the size zeste found was
Django's for 5,903. The other 4 files were not in the folder.
