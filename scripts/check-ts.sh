#!/usr/bin/env bash
#
# Gate of the TypeScript pieces: types, tests and the examples they write. Needs Bun.
#
#   scripts/check-ts.sh

set -Eeuo pipefail

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"

"${root}/scripts/check-boundary.sh"

cd -- "${root}/ts/nu9ve-draw-list"
bun install --frozen-lockfile
bun run check
bun examples/write.ts --check

echo "Checking the images of the draw list examples"
python3 -I "${root}/scripts/draw-list-examples.py" --check

echo "TypeScript pieces verified."
