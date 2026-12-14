#!/usr/bin/env bash
#
# Tests sync-core.sh against a throwaway nu9ve/core and a throwaway app, both in a temp folder.
# Touches nothing outside it. Run: scripts/test-sync-core.sh

set -Eeuo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/sync-core-test.XXXXXX")"
trap 'rm -rf -- "${work}"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid
unset NU9VE_CORE_REPO

core="${work}/core"
app="${work}/app"
failures=0
out="${work}/out.txt"

pass() { echo "ok   $1"; }
fail() {
    echo "FAIL $1" >&2
    sed 's/^/     /' "${out}" >&2
    failures=$((failures + 1))
}
# expect <ok|fail> <name> <command...>; with a third word "says:<text>", the output must contain it.
expect() {
    local want="$1" name="$2" needle=""
    shift 2
    if [[ "$1" == says:* ]]; then
        needle="${1#says:}"
        shift
    fi
    local status=0
    "$@" > "${out}" 2>&1 || status=$?
    if [[ "${want}" == ok && ${status} -ne 0 ]] || [[ "${want}" == fail && ${status} -eq 0 ]]; then
        fail "${name} (exit ${status})"
    elif [[ -n "${needle}" ]] && ! grep -qF -- "${needle}" "${out}"; then
        fail "${name} (output lacks: ${needle})"
    else
        pass "${name}"
    fi
}
commit_core() { git -C "${core}" add -A && git -C "${core}" commit -qm "$1"; }

# A small nu9ve/core.
mkdir -p "${core}/scripts" "${core}/contracts" "${core}/data/sound" "${core}/rust/nu9ve-json/target"
git -C "${core}" init -q -b main
cp "${script_dir}/sync-core.sh" "${core}/scripts/"
echo "# macOS" > "${core}/contracts/macos-app-v1.md"
echo "# MCP" > "${core}/contracts/nu9ve-mcp-v1.md"
echo '{"v":1}' > "${core}/data/theme-vectors-v1.json"
echo "click" > "${core}/data/sound/ui click.txt"
echo "target/" > "${core}/rust/.gitignore"
echo "build" > "${core}/rust/nu9ve-json/target/junk"
echo "pub fn f() {}" > "${core}/rust/nu9ve-json/lib.rs"
commit_core "first"

# An app next to it, as in ~/code/ai, that uses two contracts and the data folder.
mkdir -p "${app}/vendor"
git -C "${app}" init -q -b main
cat > "${app}/vendor/nu9ve-core.paths" <<'EOF'
# What this app uses from nu9ve/core
contracts/macos-app-v1.md
data/
EOF
sync=("${core}/scripts/sync-core.sh" --app "${app}")
vsync=("${app}/vendor/nu9ve-core/scripts/sync-core.sh" --app "${app}")

expect ok "pin HEAD from the sibling checkout" says:"Pinned nu9ve/core@" "${sync[@]}"
expect ok "copy has the declared files, the script and a path with spaces" \
    test -f "${app}/vendor/nu9ve-core/data/sound/ui click.txt" -a -f "${app}/vendor/nu9ve-core/contracts/macos-app-v1.md" -a -x "${app}/vendor/nu9ve-core/scripts/sync-core.sh"
expect fail "undeclared contract is not copied" test -e "${app}/vendor/nu9ve-core/contracts/nu9ve-mcp-v1.md"
expect ok "intact copy passes --check" says:"is current" "${vsync[@]}" --check
expect ok "intact copy passes --strict" "${vsync[@]}" --strict
expect ok "--check needs no checkout" says:"no checkout to compare against" "${vsync[@]}" --check --source "${work}/missing"
expect fail "--strict without a checkout fails" "${vsync[@]}" --strict --source "${work}/missing"

echo "edited" >> "${app}/vendor/nu9ve-core/data/theme-vectors-v1.json"
expect fail "edited file fails --check" says:"differs from its manifest" "${vsync[@]}" --check
"${sync[@]}" > /dev/null

# Windows with core.autocrlf=true: same text, CRLF bytes. --check names the cause and the fix.
cp "${app}/vendor/nu9ve-core/contracts/macos-app-v1.md" "${work}/lf.md"
printf '# macOS\r\n' > "${app}/vendor/nu9ve-core/contracts/macos-app-v1.md"
expect fail "CRLF from a Windows checkout is named" says:".gitattributes" "${vsync[@]}" --check
cp "${work}/lf.md" "${app}/vendor/nu9ve-core/contracts/macos-app-v1.md"
expect ok "back to LF passes" "${vsync[@]}" --check

# A nu9ve/core checkout with core.autocrlf=true still pins LF bytes (git archive would convert).
git -C "${core}" config core.autocrlf true
expect ok "pin from an autocrlf checkout" "${sync[@]}"
expect ok "and the copy is LF" test -z "$(LC_ALL=C tr -cd '\r' < "${app}/vendor/nu9ve-core/contracts/macos-app-v1.md")"
git -C "${core}" config --unset core.autocrlf

echo "extra" > "${app}/vendor/nu9ve-core/contracts/extra.md"
expect fail "undeclared file fails --check" says:"outside its manifest" "${vsync[@]}" --check
rm "${app}/vendor/nu9ve-core/contracts/extra.md"
expect ok "removing it passes again" "${vsync[@]}" --check

echo "# MCP v1.1" > "${core}/contracts/nu9ve-mcp-v1.md"
commit_core "change an unused contract"
expect ok "a change the app does not use is not stale" says:"is current" "${vsync[@]}" --strict

echo '{"v":2}' > "${core}/data/theme-vectors-v1.json"
commit_core "change used data"
expect ok "source ahead warns with --check" says:"changed what this app uses" "${vsync[@]}" --check
expect fail "source ahead fails with --strict" says:"theme-vectors-v1.json" "${vsync[@]}" --strict
expect ok "pin the new commit" "${sync[@]}"
expect ok "copy has the new data" grep -q '"v":2' "${app}/vendor/nu9ve-core/data/theme-vectors-v1.json"

first="$(git -C "${core}" rev-list --max-parents=0 HEAD)"
expect ok "pin an older commit" "${sync[@]}" "${first}"
expect ok "copy has the old data" grep -q '"v":1' "${app}/vendor/nu9ve-core/data/theme-vectors-v1.json"
expect ok "SOURCE names that commit" grep -q "^commit=${first}$" "${app}/vendor/nu9ve-core/SOURCE"
expect fail "unknown commit fails" "${sync[@]}" deadbeef
"${sync[@]}" > /dev/null

echo "rust/nu9ve-json" >> "${app}/vendor/nu9ve-core.paths"
expect fail "declaring a path without pinning fails --check" says:"changed after the last pin" "${vsync[@]}" --check
expect ok "pin the crate" "${sync[@]}"
expect fail "ignored build output is not in a commit pin" test -e "${app}/vendor/nu9ve-core/rust/nu9ve-json/target/junk"

echo "pub fn g() {}" >> "${core}/rust/nu9ve-json/lib.rs"
expect ok "--from copies a working tree" says:"dirty" "${sync[@]}" --from "${core}"
expect ok "--from brings the uncommitted change" grep -q 'fn g' "${app}/vendor/nu9ve-core/rust/nu9ve-json/lib.rs"
expect fail "--from leaves ignored build output out" test -e "${app}/vendor/nu9ve-core/rust/nu9ve-json/target/junk"
expect fail "the gate rejects a dirty copy" says:"working tree" "${vsync[@]}" --check
git -C "${core}" checkout -q -- rust/nu9ve-json/lib.rs
expect ok "pinning a commit cleans it" "${sync[@]}"
expect ok "and --check passes" "${vsync[@]}" --check

echo "contracts/missing-v1.md" >> "${app}/vendor/nu9ve-core.paths"
expect fail "a path missing from nu9ve/core fails" says:"does not exist" "${sync[@]}"
expect ok "a failed pin leaves the previous copy" test -f "${app}/vendor/nu9ve-core/rust/nu9ve-json/lib.rs"
sed -i.bak '/missing-v1/d' "${app}/vendor/nu9ve-core.paths" && rm "${app}/vendor/nu9ve-core.paths.bak"

echo "../outside" >> "${app}/vendor/nu9ve-core.paths"
expect fail "a path leaving nu9ve/core is refused" says:"stay inside it" "${sync[@]}"
sed -i.bak '/outside/d' "${app}/vendor/nu9ve-core.paths" && rm "${app}/vendor/nu9ve-core.paths.bak"

# An app far from nu9ve/core, next to an unrelated core/, finds ~/code/ai/core instead.
far="${work}/far/app"
mkdir -p "${far}/vendor" "${work}/far/core" "${work}/home/code/ai"
git -C "${far}" init -q -b main
git -C "${work}/far/core" init -q -b main
echo "fn main() {}" > "${work}/far/core/main.rs"
git -C "${work}/far/core" add -A && git -C "${work}/far/core" commit -qm "an app's own core"
ln -s "${core}" "${work}/home/code/ai/core"
echo "contracts/macos-app-v1.md" > "${far}/vendor/nu9ve-core.paths"
"${core}/scripts/sync-core.sh" --app "${far}" --source "${core}" > /dev/null
expect ok "without a sibling, ~/code/ai/core is found and an app's own core/ is skipped" says:"is current" \
    env HOME="${work}/home" "${far}/vendor/nu9ve-core/scripts/sync-core.sh" --app "${far}" --check

# nu9ve/inner-core: a second repo, recognized by .nu9ve-repo, pinned into vendor/nu9ve-inner-core/.
inner="${work}/inner-core"
mkdir -p "${inner}/rust/nu9ve-cloud" "${inner}/docs"
git -C "${inner}" init -q -b main
echo "nu9ve/inner-core" > "${inner}/.nu9ve-repo"
echo "pub fn session() {}" > "${inner}/rust/nu9ve-cloud/lib.rs"
echo "# plan" > "${inner}/docs/plan.md"
git -C "${inner}" add -A && git -C "${inner}" commit -qm "inner first"
echo "rust/nu9ve-cloud" > "${app}/vendor/nu9ve-inner-core.paths"
isync=("${core}/scripts/sync-core.sh" --repo inner-core --app "${app}")
visync=("${app}/vendor/nu9ve-core/scripts/sync-core.sh" --repo inner-core --app "${app}")

expect ok "pin inner-core from the sibling checkout" says:"Pinned nu9ve/inner-core@" "${isync[@]}"
expect ok "it lands in vendor/nu9ve-inner-core" test -f "${app}/vendor/nu9ve-inner-core/rust/nu9ve-cloud/lib.rs"
expect fail "an inner-core pin does not carry the script" test -e "${app}/vendor/nu9ve-inner-core/scripts/sync-core.sh"
expect ok "its SOURCE names the repo" grep -qx "repo=nu9ve/inner-core" "${app}/vendor/nu9ve-inner-core/SOURCE"
expect ok "the core copy's script checks it" says:"nu9ve/inner-core pinned at" "${visync[@]}" --check
expect ok "and --strict passes" "${visync[@]}" --strict
expect ok "the core pin is untouched" says:"nu9ve/core pinned at" "${vsync[@]}" --check

echo "edited" >> "${app}/vendor/nu9ve-inner-core/rust/nu9ve-cloud/lib.rs"
expect fail "an edited inner-core copy fails" says:"vendor/nu9ve-inner-core differs" "${visync[@]}" --check
"${isync[@]}" > /dev/null

echo "pub fn device() {}" >> "${inner}/rust/nu9ve-cloud/lib.rs"
git -C "${inner}" add -A && git -C "${inner}" commit -qm "inner second"
expect fail "inner-core ahead fails --strict" says:"nu9ve/inner-core changed what this app uses" "${visync[@]}" --strict
expect ok "re-pin inner-core" "${isync[@]}"

cp -R "${app}/vendor/nu9ve-core/." "${work}/core-pin"
rm -rf "${app}/vendor/nu9ve-inner-core" && cp -R "${work}/core-pin" "${app}/vendor/nu9ve-inner-core"
expect fail "a core pin in the inner-core folder is refused" says:"is not a pin of nu9ve/inner-core" "${visync[@]}" --check
rm -rf "${work}/core-pin"
"${isync[@]}" > /dev/null

expect fail "NU9VE_CORE_REPO does not stand in for inner-core" \
    env NU9VE_CORE_REPO="${inner}" NU9VE_INNER_CORE_REPO="${work}/missing" "${isync[@]}"
expect ok "NU9VE_INNER_CORE_REPO does" says:"Pinned nu9ve/inner-core@" env NU9VE_INNER_CORE_REPO="${inner}" "${isync[@]}"
expect fail "an unknown repo prints usage" says:"--repo <core|inner-core>" "${core}/scripts/sync-core.sh" --repo other --app "${app}"

# A folder named inner-core that is not the repo is skipped for ~/code/ai/inner-core.
far2="${work}/far2/app"
mkdir -p "${far2}/vendor" "${work}/far2/inner-core"
git -C "${far2}" init -q -b main
git -C "${work}/far2/inner-core" init -q -b main
echo "x" > "${work}/far2/inner-core/x" && git -C "${work}/far2/inner-core" add -A && git -C "${work}/far2/inner-core" commit -qm "not the repo"
ln -s "${inner}" "${work}/home/code/ai/inner-core"
echo "docs/plan.md" > "${far2}/vendor/nu9ve-inner-core.paths"
expect ok "without a sibling, ~/code/ai/inner-core is found and a look-alike is skipped" says:"Pinned nu9ve/inner-core@" \
    env HOME="${work}/home" "${core}/scripts/sync-core.sh" --repo inner-core --app "${far2}"

# nu9ve/core is also recognized by .nu9ve-repo alone.
marked="${work}/marked/core"
mkdir -p "${marked}/contracts" "${work}/marked/app/vendor"
git -C "${marked}" init -q -b main
echo "nu9ve/core" > "${marked}/.nu9ve-repo"
echo "# macOS" > "${marked}/contracts/macos-app-v1.md"
mkdir -p "${marked}/scripts" && cp "${script_dir}/sync-core.sh" "${marked}/scripts/"
git -C "${marked}" add -A && git -C "${marked}" commit -qm "marked"
git -C "${work}/marked/app" init -q -b main
echo "contracts/macos-app-v1.md" > "${work}/marked/app/vendor/nu9ve-core.paths"
expect ok "a core that also carries .nu9ve-repo is found as a sibling" says:"Pinned nu9ve/core@" "${marked}/scripts/sync-core.sh" --app "${work}/marked/app"

# --link-suite: a local door to the private repo, never committed; nothing without the repo.
mkdir -p "${inner}/docs" && echo "# Suite" > "${inner}/docs/SUITE.md"
git -C "${inner}" add -A && git -C "${inner}" commit -qm "suite entry"
expect ok "--link-suite writes SUITE.local.md" says:"Linked" "${sync[@]}" --link-suite
expect ok "SUITE.local.md points to the suite entry" grep -qF "$(cd "${inner}" && pwd)/docs/SUITE.md" "${app}/SUITE.local.md"
expect ok "SUITE.local.md stays out of git" bash -c '[[ -z "$(git -C "$1" status --porcelain -- SUITE.local.md)" ]]' _ "${app}"
expect ok "linking twice adds one exclude line" bash -c '"$@" >/dev/null && [[ $(grep -cx /SUITE.local.md "$0/.git/info/exclude") == 1 ]]' "${app}" "${sync[@]}" --link-suite
far3="${work}/far3/app"
mkdir -p "${far3}" && git -C "${far3}" init -q -b main
expect ok "without the private repo, --link-suite does nothing" says:"nothing to link" \
    env HOME="${work}/nohome" NU9VE_INNER_CORE_REPO= "${core}/scripts/sync-core.sh" --link-suite --app "${far3}"
expect fail "and writes no file" test -e "${far3}/SUITE.local.md"

expect ok "default app is the git checkout around the current folder" \
    bash -c 'cd "$1/vendor" && "$1/vendor/nu9ve-core/scripts/sync-core.sh" --check' _ "${app}"
expect fail "an unknown option prints usage" says:"sync-core.sh --check" "${vsync[@]}" --bogus

if [[ ${failures} -gt 0 ]]; then
    echo "${failures} failed" >&2
    exit 1
fi
echo "all passed"
