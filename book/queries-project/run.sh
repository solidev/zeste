#!/usr/bin/env bash
# Builds the database of the sample (its migrations and seed.sql) in
# `book_queries`, then runs every example of the chapters on queries: each
# writes its SQL, and what it read, in `out/`. Run it after a change of
# zeste; `git diff out/` says which pages to read again.
#
# It needs the PostgreSQL server of zeste's docker-compose.yml (`make db`).
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ZESTE=$(cd "$HERE/../.." && pwd)
PGURL=${QUERIES_PG:-postgres://zeste:zeste@127.0.0.1:54329}
export DATABASE_URL="$PGURL/book_queries"

psql "$PGURL/postgres" -qc "DROP DATABASE IF EXISTS book_queries" -c "CREATE DATABASE book_queries" 2>/dev/null
psql "$DATABASE_URL" -qc "CREATE EXTENSION IF NOT EXISTS postgis"
(cd "$ZESTE" && cargo run -q -p sample -- migrate >/dev/null)
psql -q -v ON_ERROR_STOP=1 "$DATABASE_URL" -f "$ZESTE/sample/seed.sql" >/dev/null

cd "$HERE"
rm -rf out
mkdir out
export CARGO_TARGET_DIR="$ZESTE/target"
cargo run -q >/dev/null

# The plugins' commands, run by the sample on the same database. The
# times change at each run.
sample() {
    local name=$1
    shift
    {
        echo "\$ $*"
        (cd "$ZESTE" && cargo run -q -p sample -- "$@" 2>&1 | sed 's/\x1b\[[0-9;]*m//g')
    } >"out/$name.txt"
}
sample cmd-jobs-list jobs-list
sample cmd-jobs-run jobs-run timetable.mark_arrived
sample cmd-jobs-runs jobs-runs
sample cmd-mail-prune mail-prune
sample cmd-storage-orphans storage-orphans --column network_station.photo

# The sample's models drawn: the pages include the D2 source.
sample cmd-diagram-mermaid diagram --format mermaid --tables network_station,network_region --columns keys
(cd "$ZESTE" && cargo run -q -p sample -- diagram --domains network,accounts,fleet,timetable,booking \
    --columns keys --group --out "$HERE/out/sample-models.d2")

# A request to the sample's server, its answer indented by jq.
(cd "$ZESTE" && exec setsid cargo run -q -p sample -- serve --bind 127.0.0.1:8091) >out/sample-serve.log 2>&1 &
SERVER=$!
trap 'kill -- "-$SERVER" 2>/dev/null' EXIT
for _ in $(seq 1 600); do curl -s -o /dev/null 127.0.0.1:8091/ && break; sleep 0.5; done
curl -s -X POST -H 'Authorization: Bearer staff-token' -H 'Content-Type: application/json' \
    -d '{"code": "L1", "name": "Atlantique", "content_src": "From *Paris*"}' \
    127.0.0.1:8091/lines | jq . >out/sample-post-lines.json
# A resource's action with a segment (actions.md).
curl -s '127.0.0.1:8091/stations/by_code/REN?fields=id,name' | jq . >out/sample-stations-by-code.json
# The dashboard, a view, and the signals, an endpoint (views.md). The
# signal changes J100: after the dashboard's reads.
curl -s -H 'Authorization: Bearer alice-token' 127.0.0.1:8091/dashboard | jq . >out/sample-dashboard.json
curl -s -H 'Authorization: Bearer alice-token' 127.0.0.1:8091/dashboard/stations/1 | jq . \
    >out/sample-dashboard-station.json
curl -s -o /dev/null -w '%{http_code}\n' -H 'Authorization: Bearer alice-token' \
    127.0.0.1:8091/dashboard/stations/paris >out/sample-dashboard-not-a-key.txt
curl -s -X POST -H 'Authorization: Bearer staff-token' 127.0.0.1:8091/dashboard | jq . \
    >out/sample-dashboard-refresh.json
curl -s -X POST -H 'Authorization: Bearer alice-token' 127.0.0.1:8091/dashboard | jq . \
    >out/sample-dashboard-refused.json
curl -s -X POST -H 'Authorization: Bearer staff-token' -H 'Content-Type: application/json' \
    -d '{"journey": "J100"}' 127.0.0.1:8091/signals/departed | jq . >out/sample-signals-departed.json
curl -s -X POST -H 'Authorization: Bearer staff-token' -H 'Content-Type: application/json' \
    -d '{"journey": "J100"}' 127.0.0.1:8091/signals/departed | jq . >out/sample-signals-again.json
(cd "$ZESTE" && cargo run -q -p sample -- routes) | sed -n '/^timetable/,/^booking/p' | sed '$d' \
    >out/sample-routes-timetable.txt
(cd "$ZESTE" && cargo run -q -p sample -- routes) | sed -n '/^(the plugins/,$p' >out/sample-routes-plugins.txt
(cd "$ZESTE" && cargo run -q -p sample -- openapi --domain booking) \
    | jq '{title: .info.title, groups: ."x-tagGroups", paths: (.paths | keys), schemas: (.components.schemas | keys)}' \
    >out/sample-openapi-domain-booking.json
curl -s -D out/sample-export-csv.headers -H 'Authorization: Bearer staff-token' \
    '127.0.0.1:8091/stations?format=csv&ordering=code&fields=code,name,region_details' \
    >out/sample-export.csv
grep -i '^content-type\|^content-disposition' out/sample-export-csv.headers | tr -d '\r' >out/sample-export-csv.txt
rm out/sample-export-csv.headers
# The OpenAPI document each user is served (openapi.md, docs.md): its
# groups and their tags, and how many operations, as anyone and as staff.
summary='"\([.paths[] | keys[]] | length) operations", (."x-tagGroups"[] | "\(.name): \(.tags | join(", "))")'
curl -s 127.0.0.1:8091/openapi.json | jq -r "$summary" >out/sample-openapi-anonymous.txt
curl -s -H 'Authorization: Bearer alice-token' 127.0.0.1:8091/openapi.json | jq -r "$summary" \
    >out/sample-openapi-alice.txt
curl -s -H 'Authorization: Bearer staff-token' 127.0.0.1:8091/openapi.json | jq -r "$summary" \
    >out/sample-openapi-staff.txt
# A reservation as alice reads it: her mode hides who booked it.
curl -s -H 'Authorization: Bearer alice-token' 127.0.0.1:8091/openapi/booking.json \
    | jq '{list: .paths["/reservations"].get.responses["200"].content["application/json"].schema,
           fields: (.components.schemas.ReservationOut_without_booked_by.properties | keys)}' \
    >out/sample-openapi-alice-reservations.json
curl -s -o /dev/null -w '%{http_code}\n' -H 'Authorization: Bearer expired' 127.0.0.1:8091/openapi.json \
    >out/sample-openapi-wrong-token.txt
# Pagination (pagination.md): the reservations by a cursor (the next page,
# a cursor sent with another ordering), the trains by limit and offset.
curl -s -H 'Authorization: Bearer staff-token' '127.0.0.1:8091/reservations?page_size=2&fields=id,code' \
    | jq . >out/sample-pagination-cursor.json
next=$(jq -r .nav.next out/sample-pagination-cursor.json)
curl -s -H 'Authorization: Bearer staff-token' \
    "127.0.0.1:8091/reservations?page_size=2&fields=id,code&cursor=$next" | jq . >out/sample-pagination-cursor-next.json
curl -s -H 'Authorization: Bearer staff-token' "127.0.0.1:8091/reservations?ordering=code&cursor=$next" \
    | jq . >out/sample-pagination-cursor-refused.json
python3 -c 'import base64, sys; s = sys.argv[1]; print(base64.urlsafe_b64decode(s + "=" * (-len(s) % 4)).decode())' \
    "$next" | jq -c . >out/sample-pagination-cursor-decoded.json
curl -s -H 'Authorization: Bearer staff-token' '127.0.0.1:8091/trains?limit=2&offset=1&fields=id,number' \
    | jq . >out/sample-pagination-offset.json
# Nested routes (nested-routes.md): a train's wagons, under it only; the
# stations of a region; a note written under a station (the body's
# station ignored; its id, a new UUID each run, left out); a station of
# another region, and the wagons asked without a token; the routes; a
# nested operation in the document.
curl -s -H 'Authorization: Bearer alice-token' '127.0.0.1:8091/trains/1/wagons?fields=id,position,kind' \
    | jq . >out/sample-nested-wagons.json
curl -s '127.0.0.1:8091/regions/3/stations?fields=id,code,name' | jq . >out/sample-nested-region-stations.json
curl -s -X POST -H 'Content-Type: application/json' -d '{"text": "Windy platform", "station": 1}' \
    '127.0.0.1:8091/stations/3/notes?fields=station,text' | jq '{text, station}' \
    >out/sample-nested-note-created.json
{
    for path in /regions/3/stations/3/notes /regions/2/stations/3/notes /stations/99/notes /trains/1/wagons /wagons; do
        echo "GET $path $(curl -s -o /dev/null -w '%{http_code}' "127.0.0.1:8091$path")"
    done
    echo "GET /trains/1/wagons (alice) $(curl -s -o /dev/null -w '%{http_code}' \
        -H 'Authorization: Bearer alice-token' 127.0.0.1:8091/trains/1/wagons)"
} >out/sample-nested-statuses.txt
(cd "$ZESTE" && cargo run -q -p sample -- routes) | sed -n '/^fleet/,/^timetable/p' | sed '$d' \
    >out/sample-routes-fleet.txt
(cd "$ZESTE" && cargo run -q -p sample -- routes) | grep -E '\{(region|station|note|journey)\}' \
    | grep -v '^  /dashboard' >out/sample-routes-nested.txt
(cd "$ZESTE" && cargo run -q -p sample -- openapi) \
    | jq '.paths["/regions/{region}/stations/{station}/notes"].get
          | {operationId, tags, parameters: [.parameters[0, 1]]}' \
    >out/sample-openapi-nested.json
# Last, as it cancels a reservation: the cancel action, ten a minute per
# user (throttling.md). The first cancels R0005, the next nine are refused
# (cancelled already), the eleventh is throttled: its status, Retry-After
# and body.
for _ in $(seq 1 10); do
    curl -s -o /dev/null -X POST -H 'Authorization: Bearer staff-token' 127.0.0.1:8091/reservations/5/cancel
done
curl -s -D out/sample-throttle-cancel.headers -o out/sample-throttle-cancel.json -X POST \
    -H 'Authorization: Bearer staff-token' 127.0.0.1:8091/reservations/5/cancel
{
    echo "POST /reservations/5/cancel"
    echo
    grep -iE '^(HTTP|retry-after)' out/sample-throttle-cancel.headers | tr -d '\r'
    echo
    jq -c . out/sample-throttle-cancel.json
} >out/sample-throttle-cancel.txt
rm out/sample-throttle-cancel.headers out/sample-throttle-cancel.json
kill -- "-$SERVER" 2>/dev/null || true
trap - EXIT
rm -f out/sample-serve.log

# mistake NAME FILE AFTER LINE: adds LINE after the line AFTER of FILE,
# writes the compiler's error (zeste's sentence and its place) to
# out/NAME.txt, and takes it back.
mistake() {
    local name=$1 file=src/$2 after=$3 line=$4
    cp "$file" "$file.orig"
    # Taken back even when the script is stopped half-way.
    trap 'mv "'"$file"'.orig" "'"$file"'" 2>/dev/null' EXIT INT TERM
    awk -v after="$after" -v line="$line" '{print} index($0, after) && !done {print line; done=1}' \
        "$file.orig" >"$file"
    cmp -s "$file" "$file.orig" && { echo "$name: nothing added" >&2; exit 1; }
    cargo check -q 2>&1 | awk '/^error/{n++} n==1' | grep -v '^ *|$' | head -"${LINES_KEPT:-6}" >"out/$name.txt" || true
    mv "$file.orig" "$file"
    trap - EXIT INT TERM
}
mistake conditions-wrong-type conditions.rs '// ANCHOR: eq' \
    '    let _ = Station::status().eq(3);'
mistake expressions-sum-i32 expressions.rs '// ANCHOR_END: sum' \
    '    let _: Vec<(Option<i32>, Option<i32>)> = db.rows(&query.clone().into_select()).await?;'
mistake loading-wrong-hop loading.rs '// ANCHOR_END: m2m' \
    '    let _ = db.load_m2m(Query::<Train>::new(), &USER_GROUPS, [3]).await?;'
mistake ctes-one-branch ctes.rs '// ANCHOR_END: extra' \
    '    let _ = SCORE.union([(Query::<Station>::new(), func::int(1))]);'
mistake ctes-extra-type ctes.rs '// ANCHOR_END: extra' \
    '    let _ = Query::<Station>::new().extra(SCORE, func::text("ten"));'
mistake ctes-row-misspelt ctes.rs '// ANCHOR_END: cte-row' \
    '    let _ = busy.c().staton();'
mistake ctes-row-wrong-type ctes.rs '// ANCHOR_END: recursive' \
    '    let _ = Query::<Region>::new().select(Below::columns((Region::id(), Region::name(), Region::name())));'
mistake ctes-row-by-text ctes.rs '// ANCHOR_END: cte-row' \
    '    let _ = busy.r().alias("b").col::<StationId>("station");'
mistake ctes-row-tuple ctes.rs '// ANCHOR_END: cte-row' \
    '    let _ = Cte::of("busy", Query::<Journey>::new().select(Journey::code()));'
mistake ctes-union-mixed ctes.rs '// ANCHOR_END: union-rows' \
    '    let _ = Query::<Station>::new().union(Query::<Station>::new().select(Station::name()));'
mistake ctes-union-other-columns ctes.rs '// ANCHOR_END: union-rows' \
    '    let _ = Query::<Station>::new().select(Station::id()).union(Query::<Region>::new().select(Region::name()));'
mistake trees-walk-misspelt trees.rs '// ANCHOR_END: descendants' \
    '    let _ = below.c().strat();'
mistake trees-walk-by-text trees.rs '// ANCHOR_END: descendants' \
    '    let _ = Station::region_id().eq(below.col::<i64>("id"));'
mistake trees-walk-raw-keys trees.rs '// ANCHOR_END: with-start' \
    '    let _: Vec<(i64, i64)> = db.rows(&Region::ancestry(vec![3, 4]).with_start()).await?;'
mistake fields-no-sql lab.rs '    pub raw: zeste::db::types::Bytes,' \
    '    pub address_again: zeste::db::types::Inet,'
mistake keys-text-key lab.rs '// ANCHOR_END: k2' \
    '#[derive(Debug, Clone, Model)] #[model(table = "lab_c2", pk = "code")] pub struct C2 { #[column(max_length = 2)] pub code: String }'
mistake keys-set-null lab.rs '// ANCHOR_END: k2' \
    '#[derive(Debug, Clone, Model)] #[model(table = "lab_n2")] pub struct N2 { pub id: i64, #[fk(Tag, on_delete = set_null)] pub tag_id: i64 }'
mistake keys-no-name lab.rs '// ANCHOR_END: k2' \
    '#[derive(Debug, Clone, Model)] #[model(table = "lab_o2")] pub struct O2 { pub id: i64, #[fk(Tag)] pub owner: i64 }'
mistake constraints-no-column lab.rs '#[unique(on(author_id, title))]' \
    '#[unique(on(id, nope))]'
LINES_KEPT=8 mistake relations-no-trait models.rs '// ANCHOR_END: compare' \
    '    let _ = Query::<network_models::Station>::new().filter(network_models::Station::departures().count().ge(2));'
mistake arrays-text arrays.rs '// ANCHOR_END: lookups' \
    '    let _ = Note::labels().overlaps(["urgent"]);'
mistake selecting-row-count-i32 selecting.rs '    stops: i64,' \
    '    #[row(expr = Station::stops().count())] busy: i32,'
LINES_KEPT=8 mistake selecting-row-misspelt selecting.rs '    stops: i64,' \
    '    #[row(from = region.nmae)] region_name: String,'
mistake selecting-row-other-model selecting.rs '// ANCHOR_END: thirteen' \
    '    let _ = Query::<Journey>::new().select(StationSheet::columns());'
mistake selecting-nested-not-option selecting.rs '    pub parent: Option<RegionBrief>,' \
    '    #[row(nested = parent)] pub again: RegionBrief,'
mistake selecting-nested-root-expr selecting.rs '    pub stations: i64,' \
    '    #[row(expr = Region::children().count())] pub children: i64,'
# The checkout's path, in the compiler's messages, is a neutral one: a
# replay from any folder writes the same files.
{ grep -rlF "$ZESTE" out || true; } | xargs -r sed -i "s|$ZESTE|/home/you/zeste|g"
echo "done: out/" >&2
