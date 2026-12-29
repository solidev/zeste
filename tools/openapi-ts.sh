#!/usr/bin/env bash
# The sample's OpenAPI document read by a TypeScript generator, as a front
# end would read it: openapi-typescript writes its types, `tsc --strict`
# checks them, and no object of the document may come out as
# `Record<string, never>` (an object of no key: a schema zeste wrote without
# `additionalProperties`).
#
#     make openapi-ts        (needs Node: `npx`, or nvm's in ~/.nvm)
#
# It writes in target/openapi-ts/, never in the repository. The first run
# fetches the two tools from npm; their major versions are pinned.
set -euo pipefail

ZESTE=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ZESTE/target/openapi-ts"
if ! command -v npx >/dev/null && [ -s "$HOME/.nvm/nvm.sh" ]; then
    # shellcheck disable=SC1091
    . "$HOME/.nvm/nvm.sh" >/dev/null
fi
command -v npx >/dev/null || { echo "openapi-ts: needs Node (npx)" >&2; exit 1; }

mkdir -p "$OUT"
cd "$ZESTE"
cargo run -q -p sample -- openapi > "$OUT/openapi.json"
cd "$OUT"
npx -y openapi-typescript@7 openapi.json -o schema.d.ts
npx -y -p typescript@5 tsc --strict --noEmit schema.d.ts
# A property typed as an object with no key: `name: Record<string, never>;`
# (the generator's own `webhooks` and `$defs` are not properties).
if grep -nE '^\s+[^ :]+\??: Record<string, never>;' schema.d.ts; then
    echo "openapi-ts: an object of the document has no key for TypeScript (above): write additionalProperties" >&2
    exit 1
fi
echo "openapi-ts: $(wc -l < schema.d.ts) lines of types in target/openapi-ts/schema.d.ts, checked by tsc"
