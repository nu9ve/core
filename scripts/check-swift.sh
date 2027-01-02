#!/usr/bin/env bash
#
# Gate of the Swift package: the boundary, then the tests and a Release build with
# warnings as errors. Runs on macOS, the only system the package supports today.
#
#   scripts/check-swift.sh

set -Eeuo pipefail

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"

"${root}/scripts/check-boundary.sh"

# Read by swift/Package.swift; see the note there on why it is not always on.
export NU9VE_STRICT_WARNINGS=1

echo "Checking the web logos (brand/web)"
python3 -I "${root}/brand/scripts/make-web.py" --check

echo "Checking the word list inside Nu9veWords"
python3 -I "${root}/scripts/words-examples.py" --check || { echo "Run scripts/words-examples.py" >&2; exit 1; }

echo "Checking what GitHub answers in the updates examples"
python3 -I "${root}/scripts/updates-examples.py" --check || { echo "Run scripts/updates-examples.py" >&2; exit 1; }

echo "Checking the images of the draw list examples"
python3 -I "${root}/scripts/draw-list-examples.py" --check || { echo "Run scripts/draw-list-examples.py" >&2; exit 1; }

echo "Checking the embedded MIDI profiles"
python3 -I "${root}/scripts/embed-midi-profiles.py" --check || { echo "Run scripts/embed-midi-profiles.py" >&2; exit 1; }

# Nu9veProfiles writes profiles.json only if it passes the crate's examples and writes alongside the crate
# (docs/profiles-pages-actions-next.md §7): its test runs this writer of the crate at the same time.
echo "Building the profiles writer of the crate"
(cd "${root}/rust" && cargo build --quiet -p nu9ve-profiles --example writer)
export NU9VE_PROFILES_RUST_WRITER="${root}/rust/target/debug/examples/writer"

# An app that supports older systems than the package compiles these sources by itself (swift/README.md).
echo "Compiling Nu9veStage for macOS 12"
xcrun swiftc -swift-version 6 -parse-as-library -typecheck -target arm64-apple-macos12.0 "${root}"/swift/Sources/Nu9veStage/*.swift

echo "Testing swift/"
swift test --package-path "${root}/swift"

echo "Capturing the sample app's screens"
python3 -I "${root}/scripts/screens-examples.py" --check
python3 -I "${root}/scripts/test-nu9ve-screens.py" --app "${root}/swift/.build/debug/NuMacShellFixture"

echo "Building swift/ in Release"
swift build --package-path "${root}/swift" -c release

echo "Comparing Nu9veScore renders with both engines"
"${root}/scripts/check-score.sh"

echo "Swift package verified."
