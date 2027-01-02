#!/usr/bin/env bash
# Publishes zeste's crates on crates.io, in the order they need one another.
#
#   tools/publish.sh             the dry run: checks, then every crate packaged
#                                and built from its archive. Uploads nothing.
#   tools/publish.sh --check     its checks alone (the order, the versions, what
#                                crates.io has): seconds, no build
#   tools/publish.sh --publish   uploads, one crate after the other. Asks for a
#                                dry run that passed on the same commit.
#
# It stops at the first refusal. Run it again: a crate whose version crates.io
# has is skipped, so it goes on where it stopped.
#
# The pace. crates.io takes five new crates in a row, then one every ten
# minutes (a crate it knows: thirty, then one a minute), unless it has raised
# the account's limit (help@crates.io).
#   DELAY       seconds after each of the first BURST uploads of a run (60)
#   BURST       how many go at that pace (5; 0 when a run follows a refusal)
#   SLOW_DELAY  seconds after each of the next (610; 60 for a raised limit or
#               for crates that are not new)
#
# The credentials are cargo's (`cargo login`, once, by hand): this script
# neither reads nor prints them.
set -euo pipefail
cd "$(dirname "$0")/.."

DELAY=${DELAY:-60}
BURST=${BURST:-5}
SLOW_DELAY=${SLOW_DELAY:-610}
# How long the index may take to show a crate, in seconds.
INDEX_WAIT=${INDEX_WAIT:-900}
CARGO=${CARGO:-cargo}
INDEX=${INDEX:-https://index.crates.io}

# The order is forced as far as `zeste`, which names every plugin as an
# optional dependency; among those free to go, what an application needs
# comes first. `order_is_right` holds this list to the manifests.
CRATES=(
    zeste-po zeste-query zeste-macros zeste-db zeste-api zeste-core
    zeste-jobs zeste-cache zeste-storage zeste-docs zeste-diagram zeste-table
    zeste-audit zeste-metrics zeste-mail zeste-events zeste-embed
    zeste-images zeste-pages zeste-translate zeste-django
    zeste
    zeste-auth zeste-cli zeste-pages-cli
)

die() {
    echo "publish: $*" >&2
    exit 1
}

# What cargo says of the workspace: one object per crate to publish, its
# version and the crates of the workspace it needs (a dev-dependency without
# a version is not published, so it does not count).
workspace() {
    $CARGO metadata --format-version 1 --no-deps --locked | jq -c '
        [.packages[] | select(.publish == null)] | (map(.name)) as $ours
        | .[] | {name, version, needs: [.dependencies[]
            | select(.name as $n | $ours | index($n))
            | select(.kind != "dev" or .req != "*") | {name, req}]}'
}

# Every crate to publish is listed, once, after those it needs.
order_is_right() {
    local seen=" " crate need
    [ "$(printf '%s\n' "${CRATES[@]}" | sort)" = "$(jq -r .name <<<"$WORKSPACE" | sort)" ] ||
        die "CRATES is not the list of the workspace's crates to publish"
    for crate in "${CRATES[@]}"; do
        for need in $(jq -r --arg c "$crate" 'select(.name == $c) | .needs[].name' <<<"$WORKSPACE"); do
            [[ "$seen" == *" $need "* ]] || die "$crate needs $need, which comes after it"
        done
        seen+="$crate "
    done
}

# One version, which the crates ask of one another exactly.
versions_agree() {
    VERSION=$(jq -r .version <<<"$WORKSPACE" | sort -u)
    [ "$(wc -l <<<"$VERSION")" = 1 ] || die "the crates have several versions: $VERSION"
    local other
    other=$(jq -r --arg v "=$VERSION" '.name as $n | .needs[] | select(.req != $v)
        | "\($n) asks for \(.name) \(.req)"' <<<"$WORKSPACE")
    [ -z "$other" ] || die "not at =$VERSION: $other"
}

# Does crates.io have this crate at VERSION? An answer that is neither the
# crate nor "unknown" stops the script: it cannot tell.
published() {
    local crate=$1 body status
    body=$(curl -sS --retry 3 -w '\n%{http_code}' "$INDEX/${crate:0:2}/${crate:2:2}/$crate") ||
        die "the index does not answer"
    status=${body##*$'\n'}
    case "$status" in
        200) jq -e --arg v "$VERSION" -s 'any(.[]; .vers == $v)' <<<"${body%$'\n'*}" >/dev/null ;;
        404 | 410 | 451) return 1 ;;
        *) die "the index answered $status for $crate" ;;
    esac
}

# Waits until the index shows CRATE, so that the next one can need it.
wait_for() {
    local crate=$1 start=$SECONDS
    until published "$crate"; do
        [ $((SECONDS - start)) -lt "$INDEX_WAIT" ] ||
            die "$crate was sent, and the index does not show it after $INDEX_WAIT s: run this again later"
        sleep 5
    done
}

clean() { [ -z "$(git status --porcelain)" ] || die "the working tree has changes: commit them first"; }

# Where a dry run that passed says so, for its commit.
stamp() { echo "target/publish/$(git rev-parse HEAD)"; }

WORKSPACE=$(workspace)
order_is_right
versions_agree
echo "${#CRATES[@]} crates at $VERSION, each after those it needs"

case "${1:-}" in
    "" | --dry-run)
        clean
        # A crate alone cannot be tried before those it needs are on crates.io;
        # together, cargo builds each archive with the others' archives.
        $CARGO publish --workspace --dry-run --locked --all-features
        mkdir -p target/publish
        touch "$(stamp)"
        echo "the dry run passed for $(git rev-parse --short HEAD): tools/publish.sh --publish"
        ;;
    --check)
        for crate in "${CRATES[@]}"; do
            if published "$crate"; then echo "  $crate: published"; else echo "  $crate: to publish"; fi
        done
        ;;
    --publish)
        clean
        [ -e "$(stamp)" ] || die "no dry run passed for this commit: run tools/publish.sh first"
        sent=0 pause=0
        for crate in "${CRATES[@]}"; do
            if published "$crate"; then
                echo "$crate $VERSION: already there"
                continue
            fi
            [ "$pause" = 0 ] || { echo "waiting $pause s"; sleep "$pause"; }
            echo "$crate $VERSION: publishing"
            # Built from its archive by the dry run, on this same commit.
            $CARGO publish -p "$crate" --locked --no-verify ||
                die "$crate was refused, nothing after it was sent: run this again once it is settled"
            wait_for "$crate"
            sent=$((sent + 1))
            if [ "$sent" -lt "$BURST" ]; then pause=$DELAY; else pause=$SLOW_DELAY; fi
        done
        echo "done: $sent published, $((${#CRATES[@]} - sent)) already there"
        ;;
    *) die "unknown argument $1 (none, --check or --publish)" ;;
esac
