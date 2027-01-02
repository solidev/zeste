#!/usr/bin/env bash
# Replays the book's tutorial, from `zeste new` to the tests, and writes what
# each command printed in `out/`. The book quotes those files: run this
# again after a change of zeste, and `git diff out/` says which pages to read.
#
#     book/tutorial-project/replay.sh        (from anywhere)
#
# It needs the PostgreSQL server of zeste's docker-compose.yml (`make db`):
# the tutorial's database is `library` on it, dropped and created again.
# Port 8080 must be free, or TUTORIAL_PORT names another (the files in
# `out/` say 8080 all the same).
#
# The project is written in `library/`, as `zeste new library` would write
# it, then each part's files are laid over it from `steps/partN/`: what a
# reader writes by hand. What the tool wrote is kept in `out/generated/`
# before it is replaced.
set -euo pipefail

# The reader's shell has no database for the tests: part 6 shows what they
# say then.
unset ZESTE_TEST_DATABASE_URL

PORT=${TUTORIAL_PORT:-8080}
export BIND=127.0.0.1:$PORT

HERE=$(cd "$(dirname "$0")" && pwd)
ZESTE=$(cd "$HERE/../.." && pwd)
PGURL=${TUTORIAL_PG:-postgres://zeste:zeste@127.0.0.1:54329}
DB=library

echo "building the zeste tool" >&2
(cd "$ZESTE" && cargo build -q -p zeste-cli)
export PATH="$ZESTE/target/debug:$PATH"

cd "$HERE"
rm -rf library out
mkdir -p out/generated

# --- helpers ----------------------------------------------------------

# run NAME CMD…: runs CMD in the project, and writes `$ CMD` and what it
# printed (both streams) to out/NAME.txt. A failure is kept, not fatal:
# some steps show one.
run() {
    local name=$1
    shift
    {
        echo "\$ $*"
        (cd "$HERE/library" && "$@" 2>&1) || echo "[exit $?]"
    } >"out/$name.txt"
}

# zeste_diagram NAME OPTION…: the models drawn by `zeste diagram`, in
# out/NAME.d2, which the pages include into a ```d2 block.
zeste_diagram() {
    local name=$1
    shift
    (cd library && zeste diagram "$@" --out "$HERE/out/$name.d2")
}

# layer PART: lays steps/PART over the project.
layer() { cp -r "steps/$1/." library/; }

# keep PART FILE…: keeps what the tool wrote, in out/generated/PART,
# before a layer replaces it.
keep() {
    local part=$1
    shift
    for f in "$@"; do
        mkdir -p "out/generated/$part/$(dirname "$f")"
        cp "library/$f" "out/generated/$part/$f"
    done
}

# mistake NAME FILE SED: makes one mistake in FILE (a sed expression),
# writes what `zeste check` says of it to out/NAME.txt, and undoes it.
mistake() {
    local name=$1 file=library/$2 expr=$3
    cp "$file" "$file.orig"
    sed -i "$expr" "$file"
    cmp -s "$file" "$file.orig" && { echo "$name: the mistake changed nothing" >&2; exit 1; }
    run "$name" zeste check
    mv "$file.orig" "$file"
    # Newer than the build of the mistake: cargo builds it again.
    touch "$file"
}

SERVER=
serve() {
    stop
    if curl -s -o /dev/null localhost:$PORT/; then
        echo "port $PORT is taken: TUTORIAL_PORT names another" >&2
        exit 1
    fi
    # A group of its own: `zeste serve` runs the application as a child.
    (cd library && exec setsid zeste serve) >"out/$1.txt" 2>&1 &
    SERVER=$!
    for _ in $(seq 1 600); do
        curl -s -o /dev/null localhost:$PORT/ && return 0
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
        while curl -s -o /dev/null localhost:$PORT/; do sleep 0.2; done
        SERVER=
    fi
}
trap stop EXIT

# api NAME METHOD PATH [TOKEN] [BODY]: one request; out/NAME.txt has the
# status and the answer, indented.
api() {
    local name=$1 method=$2 path=$3 token=${4:-} body=${5:-}
    local args=(-s -X "$method" -w '\n%{http_code}')
    [ -n "$token" ] && args+=(-H "Authorization: Bearer $token")
    [ -n "$body" ] && args+=(-H 'Content-Type: application/json' -d "$body")
    local answer
    answer=$(curl "${args[@]}" "localhost:$PORT$path")
    {
        echo "$method $path${body:+ $body}"
        echo "status: ${answer##*$'\n'}"
        local json=${answer%$'\n'*}
        echo "$json"
        [ -n "$json" ] && echo "$json" | jq . 2>/dev/null || true
    } >"out/$name.txt"
}

# --- part 1: creating a project ----------------------------------------

echo "part 1" >&2
psql "$PGURL/postgres" -qc "DROP DATABASE IF EXISTS $DB" -c "CREATE DATABASE $DB"
# Without `--zeste`, the project depends on the published crate of the
# tool's version; here, on this checkout, whose code the replay tries.
zeste new library --domain catalog --zeste "$ZESTE" >out/p1-new.txt 2>&1
# By a path that does not depend on where the checkout is.
sed -i "s|\"$ZESTE/crates/|\"../../../crates/|" library/Cargo.toml
keep p1 .env app/src/lib.rs app/src/main.rs app/tests/schema.rs
# The tutorial's server is zeste's, not the project's docker-compose.yml.
sed -i "s|postgres://library:library@127.0.0.1:5432/library|$PGURL/$DB|" library/.env
run p1-check zeste check
run p1-migrate zeste migrate
serve p1-serve
stop

# --- part 2: models and migrations -------------------------------------

echo "part 2" >&2
run p2-add-author zeste add model catalog Author name:String
run p2-add-book zeste add model catalog Book title:String year:i32
keep p2 crates/catalog/catalog-models/src/lib.rs \
    crates/catalog/catalog-models/src/author.rs crates/catalog/catalog-models/src/book.rs
layer part2
run p2-make zeste make
cp library/crates/catalog/catalog-models/migrations/0001_initial.sql out/
run p2-migrate zeste migrate
run p2-status zeste status
zeste_diagram p2-models --domains catalog --types

# --- part 3: a first resource ------------------------------------------

echo "part 3" >&2
run p3-add-books zeste add resource catalog Book --rule anyone
run p3-add-authors zeste add resource catalog Author --rule anyone
keep p3 crates/catalog/catalog-api/src/lib.rs \
    crates/catalog/catalog-api/src/books/serializers.rs \
    crates/catalog/catalog-api/src/books/views.rs \
    crates/catalog/catalog-api/src/books/filters.rs \
    crates/catalog/catalog-api/src/authors/serializers.rs
run p3-check-generated zeste check
layer part3
mistake p3-mistake-count crates/catalog/catalog-api/src/authors/serializers.rs \
    's/pub books_count: Option<i64>/pub books_count: Option<i32>/'
mistake p3-mistake-nested crates/catalog/catalog-api/src/books/serializers.rs \
    's/#\[nested(key = author_id, on_request)\]/#[nested(key = author_id, on_request, fields(id, nmae))]/'
run p3-routes zeste routes
serve p3-serve
api p3-author-1 POST /authors "" '{"name": "Frank Herbert"}'
api p3-author-2 POST /authors "" '{"name": "Ursula K. Le Guin"}'
api p3-book-1 POST /books "" '{"title": "Dune", "year": 1965, "author": 1}'
api p3-book-2 POST /books "" '{"title": "The Dispossessed", "year": 1974, "author": 2}'
api p3-book-3 POST /books "" '{"title": "A Wizard of Earthsea", "year": 1968, "author": 2}'
api p3-no-author POST /books "" '{"title": "Children of Dune", "year": 1976, "author": 9}'
api p3-invalid POST /books "" '{"title": "", "year": "soon"}'
api p3-list GET /books
api p3-one GET /books/1
api p3-missing GET /books/99
api p3-fields GET '/books?fields=title,author_details'
api p3-count GET '/authors?include=books_count'
api p3-unknown-field GET '/books?fields=price'
api p3-patch PATCH /books/1 "" '{"year": 1966}'
api p3-delete-author DELETE /authors/1
run p3-openapi zeste openapi --out ../out/p3-openapi.json
stop

# --- part 4: lists ------------------------------------------------------

echo "part 4" >&2
layer part2-status
run p4-check-unmade zeste check
run p4-make-status zeste make --name book_status
cp library/crates/catalog/catalog-models/migrations/0002_book_status.sql out/
run p4-migrate-status zeste migrate
layer part4
run p4-check-extension zeste check
layer part4-extension
run p4-make-unaccent zeste make --name unaccent
cp library/crates/catalog/catalog-models/migrations/0003_unaccent.sql out/
run p4-migrate zeste migrate
serve p4-serve
api p4-book-4 POST /books "" '{"title": "The Left Hand of Darkness", "year": 1969, "author": 2, "status": "withdrawn"}'
api p4-bad-status POST /books "" '{"title": "Dune Messiah", "year": 1969, "author": 1, "status": "lost"}'
api p4-one GET /books/1
api p4-author GET '/books?include=author_details&author=2'
api p4-author-abc GET '/books?author=abc'
api p4-status GET '/books?status=withdrawn&fields=title,status'
api p4-status-bad GET '/books?status=lost'
api p4-search GET '/books?search=guin&fields=title'
api p4-search-two GET '/books?search=le%20guin&fields=title'
api p4-ordering GET '/books?published_after=1966&ordering=-year&fields=title,year'
api p4-ordering-bad GET '/books?ordering=price&fields=title'
api p4-page GET '/books?page_size=3&page=2&fields=title'
api p4-page-last GET '/books?page_size=3&page=last&fields=title'
api p4-page-beyond GET '/books?page_size=3&page=9&fields=title'
run p4-openapi zeste openapi --out ../out/p4-openapi.json
stop

# --- part 5: users and permissions --------------------------------------

echo "part 5" >&2
sed -i 's|^zeste = { path = "../../../crates/zeste" }$|&\nzeste-auth = { path = "../../../crates/zeste-auth" }|' library/Cargo.toml
sed -i 's|^\[dependencies\]$|&\nzeste-auth.workspace = true|' library/app/Cargo.toml
echo 'ZESTE_JWT_SECRET=change-me-to-a-long-random-string' >>library/.env
layer part5
mistake p5-mistake-rule crates/catalog/catalog-api/src/books/views.rs \
    's/actions(list, retrieve)/actions(lsit, retrieve)/'
run p5-migrate zeste migrate
run p5-alice zeste create-user alice wonderland1
ZESTE_SUPERUSER_PASSWORD=builder123 run p5-bob zeste createsuperuser --username bob --email bob@library.example --noinput
serve p5-serve
api p5-token POST /auth/token "" '{"username": "alice", "password": "wonderland1"}'
ALICE=$(jq -r .access <<<"$(sed -n 3p out/p5-token.txt)")
api p5-token-bob POST /auth/token "" '{"username": "bob", "password": "builder123"}'
BOB=$(jq -r .access <<<"$(sed -n 3p out/p5-token-bob.txt)")
api p5-token-wrong POST /auth/token "" '{"username": "alice", "password": "wonderland"}'
api p5-anonymous POST /books "" '{"title": "Children of Dune", "year": 1976, "author": 1}'
api p5-member POST /books "$ALICE" '{"title": "Children of Dune", "year": 1976, "author": 1}'
api p5-staff POST /books "$BOB" '{"title": "Children of Dune", "year": 1976, "author": 1}'
api p5-anonymous-read GET '/books?fields=title&page_size=1'
stop
run p5-add-domain zeste add domain lending
run p5-add-model zeste add model lending Loan 'borrowed_on:Date' 'returned_on:Option<Date>'
keep p5 app/src/lib.rs crates/lending/lending-models/src/lib.rs \
    crates/lending/lending-models/src/loan.rs
sed -i 's|^\[dependencies\]$|&\nzeste-auth.workspace = true\ncatalog-models = { path = "../../catalog/catalog-models" }|' \
    library/crates/lending/lending-models/Cargo.toml
layer part5-lending
# A typed key of another table, or of a table no model has: what `zeste
# check` says of them (the book, Foreign keys).
mistake x-key-other-table crates/lending/lending-models/src/loan.rs \
    's/pub book_id: BookId,/pub book_id: catalog_models::AuthorId,/'
mistake x-key-misspelt crates/lending/lending-models/src/loan.rs \
    's/pub book_id: BookId,/pub book_id: zeste::table_key!("catalog_bok"),/'
run p5-make zeste make
run p5-migrate-lending zeste migrate
run p5-add-resource zeste add resource lending Loan --rule authenticated
keep p5 crates/lending/lending-api/src/loans/serializers.rs crates/lending/lending-api/src/loans/views.rs
layer part5-loans
run p5-check-deps zeste check
sed -i 's|^\[dependencies\]$|&\nzeste-auth.workspace = true\ncatalog-models = { path = "../../catalog/catalog-models" }|' \
    library/crates/lending/lending-api/Cargo.toml
cp library/crates/lending/lending-api/Cargo.toml out/generated/p5/lending-api-Cargo.toml
run p5-check zeste check
zeste_diagram p5-models --domains catalog,lending --group
mistake p5-mistake-field crates/lending/lending-api/src/loans/views.rs \
    '0,/LoanInField::Book,/s//LoanInField::Boook,/'
mistake p5-mistake-status crates/lending/lending-api/src/loans/views.rs \
    's/Book::status().eq(BookStatus::Withdrawn)/Book::status().eq("withdrawn")/'
mistake p5-mistake-hide crates/lending/lending-api/src/loans/views.rs \
    's/hide(borrower)/hide(borower)/'
mistake p5-mistake-key crates/lending/lending-api/src/loans/views.rs \
    's/.filter(Book::id().eq(book))/.filter(Book::author_id().eq(book))/'
serve p5-serve-lending
api p5-borrow POST /loans "$ALICE" '{"book": 1}'
api p5-borrow-3 POST /loans "$ALICE" '{"book": 3}'
api p5-lent POST /loans "$BOB" '{"book": 1}'
api p5-withdrawn POST /loans "$BOB" '{"book": 4}'
api p5-borrow-bob POST /loans "$BOB" '{"book": 2}'
api p5-list-alice GET /loans "$ALICE"
api p5-list-bob GET /loans "$BOB"
api p5-not-hers GET /loans/3 "$ALICE"
api p5-anonymous-loans GET /loans
stop

# --- part 6: actions and tests -----------------------------------------

echo "part 6" >&2
layer part6-rule
run p6-check-rule zeste check
layer part6
run p6-routes zeste routes
# The action in the document: its operation, the other answers' bodies
# left out.
run p6-openapi zeste openapi --out ../out/p6-openapi.json
jq '.paths["/loans/{id}/give_back"].post
    | .responses |= with_entries(if .key == "200" then . else .value |= {description} end)' \
    out/p6-openapi.json >out/p6-openapi-give-back.json
serve p6-serve
api p6-give-back POST /loans/1/give_back "$ALICE"
api p6-give-back-again POST /loans/1/give_back "$ALICE"
api p6-give-back-not-hers POST /loans/3/give_back "$ALICE"
api p6-patch PATCH /loans/2 "$ALICE" '{"book": 2}'
stop
# `zeste new` wrote the [dev-dependencies] (zeste's feature `testing`), last
# in the file: serde_json joins them.
cat >>library/app/Cargo.toml <<'EOF'
serde_json.workspace = true
EOF
(cd library && cargo build -q --tests -p app 2>&1) >&2
run p6-test-plain cargo test -q -p app
run p6-test bash -c 'set -a; . ./.env; set +a; cargo test -q -p app'
cp library/.env out/env.saved
grep -v '^ZESTE_TEST_DATABASE_URL' out/env.saved >library/.env
run p6-test-nodb bash -c 'set -a; . ./.env; set +a; cargo test -q -p app'
run p6-test-skip bash -c 'set -a; . ./.env; set +a; ZESTE_TEST_SKIP_DATABASE=1 cargo test -q -p app'
mv out/env.saved library/.env

# The contract's last checks, and what they say of data from elsewhere.
run p6-dbcheck zeste dbcheck
psql "$PGURL/$DB" -qc "UPDATE catalog_book SET status = 'lost' WHERE id = 5"
run p6-dbcheck-lost zeste dbcheck
serve p6-serve-lost
api p6-lost GET /books/5
api p6-lost-list GET '/books?fields=title'
stop
grep -A3 'lost\|panicked\|ERROR' out/p6-serve-lost.txt | head -20 >out/p6-serve-lost-errors.txt || true

# --- extras: what other chapters quote ----------------------------------

echo "extras" >&2
# serve, before it listens: what it says of its database. It goes on
# serving, so it is stopped once it has spoken.
said() {
    local name=$1
    shift
    {
        echo "\$ $*"
        (cd library && timeout 20 "$@" 2>&1) || true
    } >"out/$name.txt"
}
said x-serve-no-database env DATABASE_URL=postgres://zeste:zeste@127.0.0.1:1/library zeste serve --bind 127.0.0.1:8081
psql "$PGURL/postgres" -qc "DROP DATABASE IF EXISTS library_empty" -c "CREATE DATABASE library_empty"
said x-serve-unmigrated env DATABASE_URL="$PGURL/library_empty" zeste serve --bind 127.0.0.1:8081
psql "$PGURL/postgres" -qc "DROP DATABASE library_empty"
run x-setting-wrong env ZESTE_BODY_LIMIT=64M zeste migrate
run x-setting-unread env ZESTE_CORS_ORIGIN=https://example.com zeste check
run x-help zeste help-app
# One operation of the document, its query parameters but `fields` left out.
run x-openapi zeste openapi --out ../out/x-openapi.json
jq '.paths["/books/{id}"].patch | .parameters |= map(select(.in == "path"))' \
    out/x-openapi.json >out/x-openapi-patch.json

# Permissions: a slug misspelt is found by dbcheck, which has the groups;
# a path of hide(..) is checked to its end.
psql "$PGURL/$DB" -qc "INSERT INTO auth_group (name, slug) VALUES ('Librarians', 'librarians')"
cp library/crates/catalog/catalog-api/src/books/views.rs out/views.saved
sed -i 's|^#\[rule(staff)\]$|#[rule(staff)]\n#[rule(group("librarains"))]|' library/crates/catalog/catalog-api/src/books/views.rs
run x-dbcheck-slug zeste dbcheck
cp out/views.saved library/crates/catalog/catalog-api/src/books/views.rs
rm out/views.saved

# The project as a reader would commit it: formatted.
(cd library && cargo fmt --all)

# The server's log is in colours on a terminal; the book quotes it plain.
sed -i 's/\x1b\[[0-9;]*m//g' out/*.txt

# The checkout's path, in the compiler's messages, is a neutral one: a
# replay from any folder writes the same files.
{ grep -rlF "$ZESTE" out || true; } | xargs -r sed -i "s|$ZESTE|/home/you/zeste|g"
if [ "$PORT" != 8080 ]; then
    { grep -rlF ":$PORT" out || true; } | xargs -r sed -i "s|:$PORT|:8080|g"
fi

echo "done: out/" >&2
