#!/usr/bin/env bash
#
# Nu9veScore sounds exactly as the two engines it joined: renders the fixtures with a Release build and
# compares the samples' SHA-256 with swift/Tests/Nu9veScoreTests/Fixtures/goldens.json. A change that
# moves a single sample of either revision fails here. It also prints how many times faster than real time
# each render ran: Nu9veScore builds with -Ounchecked in Release, and a slower engine shows up here.
#
#   scripts/check-score.sh

set -Eeuo pipefail

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
fixtures="${root}/swift/Tests/Nu9veScoreTests/Fixtures"
work="$(mktemp -d "${TMPDIR:-/tmp}/nu9ve-score.XXXXXX")"
trap 'rm -rf -- "${work}"' EXIT

python3 -I "${root}/scripts/score-fixtures.py" --check
swift build --package-path "${root}/swift" -c release --product Nu9veScoreFixture > /dev/null
renderer="$(swift build --package-path "${root}/swift" -c release --show-bin-path)/Nu9veScoreFixture"

failures=0
while IFS=$'\t' read -r manifest schema revision expected; do
    start="$(python3 -I -c 'import time; print(time.time())')"
    "${renderer}" render --manifest "${fixtures}/${manifest}" --out "${work}/out.wav" --schema "${schema}" --revision "${revision}" > /dev/null
    elapsed="$(python3 -I -c 'import sys, time; print(time.time() - float(sys.argv[1]))' "${start}")"
    speed="$(python3 -I -c 'import os, struct, sys; f = sys.argv[1]; head = open(f, "rb").read(44); print("%.1f" % ((os.path.getsize(f) - 44) / struct.unpack_from("<I", head, 28)[0] / float(sys.argv[2])))' "${work}/out.wav" "${elapsed}")"
    actual="$(tail -c +45 "${work}/out.wav" | shasum -a 256 | cut -d' ' -f1)"
    if [[ "${actual}" == "${expected}" ]]; then
        echo "ok   ${manifest} revision ${revision} (${speed}x real time)"
    else
        echo "FAIL ${manifest} revision ${revision}: ${actual} != ${expected}" >&2
        failures=$((failures + 1))
    fi
done < <(python3 -I -c 'import json,sys; [print("\t".join([r["manifest"], r["schema"], str(r["revision"]), r["samples_sha256"]])) for r in json.load(open(sys.argv[1]))["renders"]]' "${fixtures}/goldens.json")

[[ ${failures} -eq 0 ]] || exit 1
echo "Nu9veScore renders match both engines."
