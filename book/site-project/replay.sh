#!/usr/bin/env bash
# Replays the book's tutorial of pages, "A library site", from `zeste new`
# to the tests, and writes what each command printed and each page answered
# in `out/`. The book quotes those files: run this again after a change of
# zeste, and `git diff out/` says which pages to read.
#
#     book/site-project/replay.sh        (from anywhere)
#
# It needs the PostgreSQL server of zeste's docker-compose.yml (`make db`):
# the tutorial's database is `library_site` on it, dropped and created
# again. Port 8080 must be free, or TUTORIAL_PORT names another (the files
# in `out/` say 8080 all the same).
#
# The project is written in `library/`, as `zeste new library` would write
# it, then each part's files are laid over it from `steps/partN/`: what a
# reader writes by hand. What the tool wrote is kept in `out/generated/`
# before it is replaced.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ZESTE=$(cd "$HERE/../.." && pwd)
PGURL=${TUTORIAL_PG:-postgres://zeste:zeste@127.0.0.1:54329}
DB=library_site
PORT=${TUTORIAL_PORT:-8080}
SITE=http://localhost:$PORT
export BIND=127.0.0.1:$PORT

echo "building the zeste tool" >&2
(cd "$ZESTE" && cargo build -q -p zeste-cli -p zeste-pages-cli)
export PATH="$ZESTE/target/debug:$PATH"

cd "$HERE"
rm -rf library out
mkdir -p out/generated

# --- helpers ----------------------------------------------------------

# run NAME CMD…: runs CMD in the project, and writes `$ CMD` and what it
# printed (both streams) to out/NAME.txt. A failure is kept, not fatal.
run() {
    local name=$1
    shift
    {
        echo "\$ $*"
        (cd "$HERE/library" && "$@" 2>&1) || echo "[exit $?]"
    } >"out/$name.txt"
}

# layer PART: lays steps/PART over the project.
layer() { cp -r "steps/$1/." library/; }

# keep PART FILE…: keeps what the tool wrote, in out/generated/PART.
keep() {
    local part=$1
    shift
    for f in "$@"; do
        mkdir -p "out/generated/$part/$(dirname "$f")"
        cp "library/$f" "out/generated/$part/$f"
    done
}

SERVER=
serve() {
    stop
    if curl -s -o /dev/null "$SITE/"; then
        echo "port $PORT is taken: TUTORIAL_PORT names another" >&2
        exit 1
    fi
    (cd library && exec setsid zeste serve) >"out/$1.txt" 2>&1 &
    SERVER=$!
    for _ in $(seq 1 600); do
        curl -s -o /dev/null "$SITE/" && return 0
        kill -0 "$SERVER" 2>/dev/null || { cat "out/$1.txt" >&2; exit 1; }
        sleep 0.5
    done
    echo "the server did not start" >&2
    exit 1
}
stop() {
    if [ -n "$SERVER" ]; then
        kill -- "-$SERVER" 2>/dev/null || kill "$SERVER" 2>/dev/null || true
        wait "$SERVER" 2>/dev/null || true
        while curl -s -o /dev/null "$SITE/"; do sleep 0.2; done
        SERVER=
    fi
}
trap stop EXIT

# page NAME METHOD PATH [FORM] [HEADER…]: one request, as a browser makes
# it (its cookies in out/cookies.txt, kept from one request to the next;
# a form posted from the site). out/NAME.txt has the request, the status,
# the headers that matter, and the HTML.
page() {
    local name=$1 method=$2 path=$3 form=${4:-}
    shift 4 2>/dev/null || shift $#
    local args=(-s -X "$method" -D out/headers.tmp -b out/cookies.txt -c out/cookies.txt)
    if [ "$method" = POST ]; then
        args+=(-H 'Content-Type: application/x-www-form-urlencoded' -H "Origin: $SITE" -d "$form")
    fi
    for header in "$@"; do args+=(-H "$header"); done
    local body
    body=$(curl "${args[@]}" "$SITE$path")
    {
        echo "$method $path${form:+  $form}"
        head -1 out/headers.tmp | tr -d '\r' | cut -d' ' -f2-
        grep -iE '^(location|cache-control|etag|set-cookie|content-type):' out/headers.tmp \
            | tr -d '\r' | sed -E 's/(zeste_(access|refresh)=)[^;]*/\1…/' || true
        [ -n "$body" ] && { echo; echo "$body"; }
    } >"out/$name.txt"
    rm -f out/headers.tmp
}

# --- part 1: a first page ----------------------------------------------

echo "part 1" >&2
psql "$PGURL/postgres" -qc "DROP DATABASE IF EXISTS $DB" -c "CREATE DATABASE $DB"
# Without `--zeste`, the project depends on the published crate of the
# tool's version; here, on this checkout, whose code the replay tries.
zeste new library --domain catalog --zeste "$ZESTE" >out/p1-new.txt 2>&1
sed -i "s|\"$ZESTE/crates/|\"../../../crates/|" library/Cargo.toml
sed -i "s|postgres://library:library@127.0.0.1:5432/library|$PGURL/$DB|" library/.env
run p1-add-author zeste add model catalog Author name:String slug:String
run p1-add-book zeste add model catalog Book title:String slug:String year:i32
layer part1
run p1-make zeste make
run p1-migrate zeste migrate
cp steps/seed.sql library/seed.sql
psql "$PGURL/$DB" -q -f library/seed.sql
run p1-add-layer zeste add layer catalog pages
keep p1 app/src/lib.rs crates/catalog/catalog-pages/src/lib.rs \
    crates/catalog/catalog-pages/Cargo.toml crates/catalog/catalog-pages/templates/base.html
layer part1-home
run p1-routes zeste routes
serve p1-serve
page p1-home GET /
page p1-nothing GET /nothing
stop

# --- part 2: the catalogue as functions --------------------------------

echo "part 2" >&2
layer part2
serve p2-serve
page p2-books GET /books
page p2-book GET /books/dune
page p2-book-missing GET /books/nothing
page p2-book-slash GET /books/dune/
stop

# --- part 3: the catalogue as a page set -------------------------------

echo "part 3" >&2
rm -r library/crates/catalog/catalog-pages/src/catalogue
layer part3-before
run p3-add-pages zeste add pages catalog Book
keep p3 crates/catalog/catalog-pages/src/books/mod.rs crates/catalog/catalog-pages/src/lib.rs \
    crates/catalog/catalog-pages/src/books/list.html \
    crates/catalog/catalog-pages/src/books/detail.html \
    crates/catalog/catalog-pages/src/books/form.html \
    crates/catalog/catalog-pages/templates/fields.html \
    crates/catalog/catalog-models/src/book.rs
run p3-routes-generated zeste routes
layer part3
run p3-routes zeste routes
serve p3-serve
page p3-books GET /books
page p3-book GET /books/dune
page p3-author GET /authors/ursula-le-guin
page p3-new GET /books/new
stop

# --- part 4: search, filters, ordering, pages --------------------------

echo "part 4" >&2
layer part4
serve p4-serve
page p4-books GET /books
page p4-page-2 GET '/books?page=2'
page p4-search GET '/books?search=dune'
page p4-ordering GET '/books?ordering=-year'
page p4-filter GET '/books?author=2&available=true'
page p4-filter-wrong GET '/books?author=two'
stop

# --- part 5: members and rights ----------------------------------------

echo "part 5" >&2
sed -i 's|^zeste = { path = "../../../crates/zeste" }$|&\nzeste-auth = { path = "../../../crates/zeste-auth" }|' library/Cargo.toml
sed -i 's|^\[dependencies\]$|&\nzeste-auth.workspace = true|' library/app/Cargo.toml
echo 'ZESTE_JWT_SECRET=change-me-to-a-long-random-string' >>library/.env
layer part5
run p5-migrate zeste migrate
run p5-alice zeste create-user alice wonderland1
ZESTE_SUPERUSER_PASSWORD=builder123 run p5-bob zeste createsuperuser --username bob --email bob@library.example --noinput
run p5-routes zeste routes
serve p5-serve
rm -f out/cookies.txt
page p5-new-anonymous GET /books/new
page p5-sign-in GET '/sign-in?next=%2Fbooks%2Fnew'
page p5-sign-in-wrong POST /auth/token 'username=alice&password=nope&next=%2Fbooks%2Fnew' \
    "Referer: $SITE/sign-in?next=%2Fbooks%2Fnew"
page p5-sign-in-alice POST /auth/token 'username=alice&password=wonderland1&next=%2Faccount'
page p5-account GET /account
page p5-new-member GET /books/new
page p5-sign-in-bob POST /auth/token 'username=bob&password=builder123&next=%2Fbooks%2Fnew'
page p5-new-staff GET /books/new
stop

# --- part 6: forms ------------------------------------------------------

echo "part 6" >&2
serve p6-serve
page p6-create-wrong POST /books/new 'title=&slug=dune&year=soon&author=9&unchecked=available'
page p6-create-taken POST /books/new 'title=Dune&slug=dune&year=1965&author=1&unchecked=available&available=true'
page p6-create POST /books/new 'title=Dune+Messiah&slug=dune-messiah&year=1969&author=1&unchecked=available&available=true'
page p6-created GET /books/dune-messiah
page p6-edit GET /books/dune-messiah/edit
page p6-update POST /books/dune-messiah/edit 'title=Dune+Messiah&slug=dune-messiah&year=1969&author=1&unchecked=available'
page p6-delete-confirm GET /books/dune-messiah/delete
page p6-delete POST /books/dune-messiah/delete ''
page p6-deleted GET /books/dune-messiah
stop

# --- part 7: actions -----------------------------------------------------

echo "part 7" >&2
layer part7
run p7-routes zeste routes
serve p7-serve
rm -f out/cookies.txt
page p7-borrow-anonymous POST /books/dune/borrow ''
page p7-sign-in POST /auth/token 'username=alice&password=wonderland1&next=%2Fbooks%2Fdune'
page p7-borrow POST /books/dune/borrow ''
page p7-borrowed GET /books/dune
for n in 1 2 3 4; do page "p7-contact-$n" POST /contact 'message=Hello'; done
stop

# --- part 8: pages of their own: the home page, kept -------------------

echo "part 8" >&2
layer part8
serve p8-serve
rm -f out/cookies.txt
page p8-home GET /
ETAG=$(grep -i '^etag:' out/p8-home.txt | cut -d' ' -f2- || true)
page p8-home-again GET / '' "If-None-Match: $ETAG"
stop

# --- part 9: feeds and sitemaps -----------------------------------------

echo "part 9" >&2
layer part9
serve p9-serve
page p9-feed GET /feed.xml
page p9-sitemap GET /sitemap.xml
stop

# --- part 10: tests -------------------------------------------------------

echo "part 10" >&2
layer part10
(cd library && cargo build -q --tests -p app 2>&1) >&2
run p10-test bash -c 'set -a; . ./.env; set +a; ZESTE_TEST_DATABASE_URL=$DATABASE_URL cargo test -q -p app'
run p10-check zeste check

# --- part 11: two languages ---------------------------------------------

echo "part 11" >&2
sed -i 's|^crates = "crates"$|&\n# The site'"'"'s languages, the master first: its URLs and its texts.\nlanguages = ["en", "fr"]|' library/Cargo.toml
layer part11
run p11-messages zeste messages -p catalog-pages
keep p11 crates/catalog/catalog-pages/locale/fr.po crates/catalog/catalog-pages/locale/en.po
run p11-check-untranslated zeste check
layer part11-fr
run p11-messages-again zeste messages
run p11-check zeste check
run p11-routes zeste routes
serve p11-serve
page p11-home GET /
page p11-home-fr GET /fr
page p11-books-fr GET /fr/livres
stop
run p11-test bash -c 'set -a; . ./.env; set +a; ZESTE_TEST_DATABASE_URL=$DATABASE_URL cargo test -q -p app'

# The project as a reader would commit it: formatted.
(cd library && cargo fmt --all)
sed -i 's/\x1b\[[0-9;]*m//g' out/*.txt

# The checkout's path, in the compiler's messages, is a neutral one: a
# replay from any folder writes the same files.
{ grep -rlF "$ZESTE" out || true; } | xargs -r sed -i "s|$ZESTE|/home/you/zeste|g"
if [ "$PORT" != 8080 ]; then
    { grep -rlF ":$PORT" out || true; } | xargs -r sed -i "s|:$PORT|:8080|g"
fi
rm -f out/cookies.txt

echo "done: out/" >&2
