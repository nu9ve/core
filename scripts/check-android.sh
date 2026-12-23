#!/usr/bin/env bash
#
# Paints the examples of nu9ve-draw-list-v1 on an Android device or emulator and compares them with their images: on a
# bitmap, on the GPU and on the GPU from a recorded picture. It installs nothing: it runs from /data/local/tmp with
# app_process and deletes what it left.
#
#   scripts/check-android.sh [<serial>]     without one, the only device connected
#
# Needs the Android SDK (ANDROID_HOME, or where Android Studio leaves it) and JDK 17 or later.

set -Eeuo pipefail

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
sdk="${ANDROID_HOME:-${HOME}/Library/Android/sdk}"
[[ -d "${sdk}/build-tools" ]] || { echo "check-android: no Android SDK at ${sdk}; set ANDROID_HOME" >&2; exit 2; }
export ANDROID_HOME="${sdk}"
adb=("${sdk}/platform-tools/adb")
if [[ $# -gt 0 ]]; then adb+=(-s "$1"); fi
[[ "$("${adb[@]}" get-state 2>/dev/null)" == device ]] || { echo "check-android: no device" >&2; exit 2; }
d8="$(find "${sdk}/build-tools" -maxdepth 2 -name d8 | sort -V | tail -1)"
platform="$(find "${sdk}/platforms" -maxdepth 2 -name android.jar | sort -V | tail -1)"

"${root}/kotlin/gradlew" -p "${root}/kotlin" --quiet :nu9ve-draw-list-canvas:deviceJars
work="$(mktemp -d)"
there="/data/local/tmp/nu9ve-draw-list"
trap 'rm -rf "${work}"; "${adb[@]}" shell rm -rf "${there}"' EXIT
# d8 fills the screen when its R8 is older than Kotlin's metadata, which it only copies: it speaks only if it fails.
"${d8}" --min-api 31 --lib "${platform}" --output "${work}/check.jar" \
    "${root}"/kotlin/nu9ve-draw-list-canvas/build/device/*.jar >"${work}/d8.log" 2>&1 || { tail -40 "${work}/d8.log" >&2; exit 1; }

"${adb[@]}" shell "rm -rf ${there} && mkdir -p ${there}"
"${adb[@]}" push "${work}/check.jar" "${root}/data/draw-list-examples-v1.json" "${root}/data/draw-list-examples-v1" "${there}/" >/dev/null
"${adb[@]}" shell "CLASSPATH=${there}/check.jar app_process ${there} nu9ve.drawlist.canvas.CheckDrawListKt ${there} 2>&1" |
    # The emulator's own chatter about its GPU.
    { grep -v '^s_gl' || true; }
