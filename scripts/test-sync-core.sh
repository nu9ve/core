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
unset NU9VE_CORE_REPO NU9VE_EXTRA_REPO NU9VE_EXTRA_TWO_REPO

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

# PowerShell scripts, with their BOM, under this repo's own .gitattributes. An app that keeps LF everywhere commits the
# copy as LF, so the manifest must be of LF bytes, or a fresh clone fails.
cp "${script_dir}/../.gitattributes" "${core}/.gitattributes"
mkdir -p "${core}/scripts/windows"
printf '\357\273\277# Año\nWrite-Output 1\n' > "${core}/scripts/windows/qa.ps1"
echo "scripts/windows" >> "${app}/vendor/nu9ve-core.paths"
# What an app that pinned before has: CRLF bytes, kept by its -text rule.
echo '*.ps1 text eol=crlf' >> "${core}/.gitattributes"
commit_core "scripts with CRLF"
echo 'vendor/nu9ve-core/** -text' > "${app}/.gitattributes"
"${sync[@]}" > /dev/null
expect fail "the old rule pinned CRLF" test -z "$(LC_ALL=C tr -cd '\r' < "${app}/vendor/nu9ve-core/scripts/windows/qa.ps1")"
git -C "${app}" add -A && git -C "${app}" commit -qm "pinned before"
cp "${script_dir}/../.gitattributes" "${core}/.gitattributes"
commit_core "scripts with LF"
expect ok "that app pins again" "${vsync[@]}"
expect ok "the scripts come as LF, with their BOM" cmp "${core}/scripts/windows/qa.ps1" "${app}/vendor/nu9ve-core/scripts/windows/qa.ps1"
for rule in 'vendor/nu9ve-core/** -text' '* text=auto eol=lf'; do
    echo "${rule}" > "${app}/.gitattributes"
    git -C "${app}" add -A && git -C "${app}" commit -qm "pin with ${rule}"
    rm -rf "${work}/clone"
    git clone -q "${app}" "${work}/clone"
    expect ok "a fresh clone passes with ${rule}" "${work}/clone/vendor/nu9ve-core/scripts/sync-core.sh" --app "${work}/clone" --source "${work}/missing" --check
done

# The rest of the tests go back to commits without that folder.
sed -i.bak '/^scripts\/windows$/d' "${app}/vendor/nu9ve-core.paths" && rm "${app}/vendor/nu9ve-core.paths.bak"
"${sync[@]}" > /dev/null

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

# nu9ve/extra: another repo, recognized by .nu9ve-repo, pinned into vendor/nu9ve-extra/ with --repo.
extra="${work}/extra"
mkdir -p "${extra}/rust/nu9ve-thing" "${extra}/docs"
git -C "${extra}" init -q -b main
echo "nu9ve/extra" > "${extra}/.nu9ve-repo"
echo "pub fn one() {}" > "${extra}/rust/nu9ve-thing/lib.rs"
echo "# plan" > "${extra}/docs/plan.md"
git -C "${extra}" add -A && git -C "${extra}" commit -qm "extra first"
echo "rust/nu9ve-thing" > "${app}/vendor/nu9ve-extra.paths"
esync=("${core}/scripts/sync-core.sh" --repo extra --app "${app}")
vesync=("${app}/vendor/nu9ve-core/scripts/sync-core.sh" --repo extra --app "${app}")

expect ok "pin extra from the sibling checkout" says:"Pinned nu9ve/extra@" "${esync[@]}"
expect ok "it lands in vendor/nu9ve-extra" test -f "${app}/vendor/nu9ve-extra/rust/nu9ve-thing/lib.rs"
expect fail "an extra pin does not carry the script" test -e "${app}/vendor/nu9ve-extra/scripts/sync-core.sh"
expect ok "its SOURCE names the repo" grep -qx "repo=nu9ve/extra" "${app}/vendor/nu9ve-extra/SOURCE"
expect ok "the core copy's script checks it" says:"nu9ve/extra pinned at" "${vesync[@]}" --check
expect ok "and --strict passes" "${vesync[@]}" --strict
expect ok "the core pin is untouched" says:"nu9ve/core pinned at" "${vsync[@]}" --check

echo "edited" >> "${app}/vendor/nu9ve-extra/rust/nu9ve-thing/lib.rs"
expect fail "an edited extra copy fails" says:"vendor/nu9ve-extra differs" "${vesync[@]}" --check
"${esync[@]}" > /dev/null

echo "pub fn two() {}" >> "${extra}/rust/nu9ve-thing/lib.rs"
git -C "${extra}" add -A && git -C "${extra}" commit -qm "extra second"
expect fail "extra ahead fails --strict" says:"nu9ve/extra changed what this app uses" "${vesync[@]}" --strict
expect ok "re-pin extra" "${esync[@]}"

cp -R "${app}/vendor/nu9ve-core/." "${work}/core-pin"
rm -rf "${app}/vendor/nu9ve-extra" && cp -R "${work}/core-pin" "${app}/vendor/nu9ve-extra"
expect fail "a core pin in the extra folder is refused" says:"is not a pin of nu9ve/extra" "${vesync[@]}" --check
rm -rf "${work}/core-pin"
"${esync[@]}" > /dev/null

expect fail "NU9VE_CORE_REPO does not stand in for extra" \
    env NU9VE_CORE_REPO="${extra}" NU9VE_EXTRA_REPO="${work}/missing" "${esync[@]}"
expect ok "NU9VE_EXTRA_REPO does" says:"Pinned nu9ve/extra@" env NU9VE_EXTRA_REPO="${extra}" "${esync[@]}"
echo "docs/plan.md" > "${app}/vendor/nu9ve-extra-two.paths"
expect ok "a dashed name reads NU9VE_EXTRA_TWO_REPO" says:"into vendor/nu9ve-extra-two" \
    env NU9VE_EXTRA_TWO_REPO="${extra}" "${core}/scripts/sync-core.sh" --repo extra-two --app "${app}"
expect fail "a repo name that is not a plain name prints usage" says:"--repo <name>" "${core}/scripts/sync-core.sh" --repo ../other --app "${app}"

# A folder named extra that is not the repo is skipped for ~/code/ai/extra.
far2="${work}/far2/app"
mkdir -p "${far2}/vendor" "${work}/far2/extra"
git -C "${far2}" init -q -b main
git -C "${work}/far2/extra" init -q -b main
echo "x" > "${work}/far2/extra/x" && git -C "${work}/far2/extra" add -A && git -C "${work}/far2/extra" commit -qm "not the repo"
ln -s "${extra}" "${work}/home/code/ai/extra"
echo "docs/plan.md" > "${far2}/vendor/nu9ve-extra.paths"
expect ok "without a sibling, ~/code/ai/extra is found and a look-alike is skipped" says:"Pinned nu9ve/extra@" \
    env HOME="${work}/home" "${core}/scripts/sync-core.sh" --repo extra --app "${far2}"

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

expect ok "default app is the git checkout around the current folder" \
    bash -c 'cd "$1/vendor" && "$1/vendor/nu9ve-core/scripts/sync-core.sh" --check' _ "${app}"
expect fail "an unknown option prints usage" says:"sync-core.sh --check" "${vsync[@]}" --bogus

if [[ ${failures} -gt 0 ]]; then
    echo "${failures} failed" >&2
    exit 1
fi
echo "all passed"
