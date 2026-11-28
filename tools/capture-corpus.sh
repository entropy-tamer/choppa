#!/usr/bin/env bash
# Capture a corpus of real command output for choppa audit benchmarking.
#
# READ-ONLY with respect to every project it touches. The only writes are to
# the corpus directory itself. Commands that mutate a repo (git commit, push,
# cargo fix, biome --write) are never run here.
#
# Some commands write to their own build caches (target/, node_modules/,
# __pycache__/). That is normal development activity, not project mutation,
# and it is the only way to get genuine tool output rather than a fixture
# invented by hand. Nothing in a tracked file is touched.
#
# Usage: capture-corpus.sh <corpus-dir> [--fresh]
#
# Idempotent by default: a sample whose output file already exists is left
# alone, so re-running only picks up newly added captures. --fresh truncates
# the manifest and re-captures everything, which costs a full cargo test cycle.

set -uo pipefail

CORPUS="${1:?usage: capture-corpus.sh <corpus-dir> [--fresh]}"
FRESH="${2:-}"
mkdir -p "$CORPUS"
MANIFEST="$CORPUS/manifest.jsonl"

if [ "$FRESH" = "--fresh" ] || [ ! -s "$MANIFEST" ]; then
    : >"$MANIFEST"
fi

CHOPPA_HOME="$HOME/src/choppa"
R_HOME="$HOME/src/r"
LLAMA="$HOME/src/llama.cpp"
TOD="$HOME/src/tod"
ANSIBLE="$HOME/ansible"

# emit <id> <cwd> <command> -- runs the command, stores merged output, records it
emit() {
    local id="$1" cwd="$2" cmd="$3"
    local out="$CORPUS/$id.txt"
    local tmp
    tmp="$(mktemp)"

    # Idempotence: a captured sample is not recaptured unless --fresh.
    if [ -s "$out" ] && [ "$FRESH" != "--fresh" ]; then
        grep -q "\"id\":\"$id\"" "$MANIFEST" 2>/dev/null || {
            bytes=$(stat -c %s "$out")
            lines=$(wc -l <"$out")
            printf '{"id":"%s","command":"%s","cwd":"%s","rc":0,"bytes":%d,"lines":%d,"ms":0,"git_rev":"%s","captured_at":"%s"}\n' \
                "$id" "$(printf '%s' "$cmd" | sed 's/\\/\\\\/g; s/"/\\"/g')" \
                "$cwd" "$bytes" "$lines" "$(git -C "$cwd" rev-parse --short HEAD 2>/dev/null || echo none)" \
                "$(date -Iseconds)" >>"$MANIFEST"
        }
        printf '  keep  %-28s (already captured)\n' "$id"
        rm -f "$tmp"
        return 0
    fi

    local start end rc bytes lines
    start=$(date +%s%N)
    ( cd "$cwd" 2>/dev/null && eval "$cmd" ) >"$tmp" 2>&1
    rc=$?
    end=$(date +%s%N)

    if [ ! -s "$tmp" ]; then
        echo "  skip  $id (empty, rc=$rc)" >&2
        rm -f "$tmp"
        return 0
    fi

    mv "$tmp" "$out"
    bytes=$(stat -c %s "$out")
    lines=$(wc -l <"$out")
    local rev="none"
    rev=$(git -C "$cwd" rev-parse --short HEAD 2>/dev/null || echo none)

    printf '{"id":"%s","command":"%s","cwd":"%s","rc":%d,"bytes":%d,"lines":%d,"ms":%d,"git_rev":"%s","captured_at":"%s"}\n' \
        "$id" "$(printf '%s' "$cmd" | sed 's/\\/\\\\/g; s/"/\\"/g')" \
        "$cwd" "$rc" "$bytes" "$lines" \
        "$(( (end - start) / 1000000 ))" "$rev" \
        "$(date -Iseconds)" >>"$MANIFEST"

    printf '  ok    %-28s %8d B %6d lines  %5d ms\n' "$id" "$bytes" "$lines" "$(( (end - start) / 1000000 ))"
}

echo "capturing into $CORPUS"

# ---------------------------------------------------------------- git
emit git-status-choppa    "$CHOPPA_HOME"  "git status"
emit git-status-r         "$R_HOME"       "git status"
emit git-status-tod       "$TOD"          "git status"
emit git-log-choppa       "$CHOPPA_HOME"  "git log -30"
emit git-log-r            "$R_HOME"       "git log -40"
emit git-branch-all       "$CHOPPA_HOME"  "git branch -a -vv"
emit git-diff-staged      "$CHOPPA_HOME"  "git diff --stat HEAD"
emit git-diff-r           "$R_HOME"       "git diff --stat HEAD"
emit git-remote-verbose   "$CHOPPA_HOME"  "git remote -v"
emit git-submodule        "$CHOPPA_HOME"  "git submodule status"

# ---------------------------------------------------------------- cargo / rust
emit cargo-test-choppa    "$CHOPPA_HOME"  "cargo test --quiet 2>&1"
emit cargo-clippy-choppa  "$CHOPPA_HOME"  "cargo clippy --all-targets 2>&1 | tail -120"
emit cargo-build-fresh    "$CHOPPA_HOME"  "touch src/lib.rs && cargo build --release 2>&1"
emit cargo-test-tod       "$TOD"          "cargo test --workspace --quiet 2>&1 | tail -80"
emit cargo-clippy-tod     "$TOD"          "cargo clippy --workspace 2>&1 | tail -150"

# ---------------------------------------------------------------- node / vitest
emit vitest-pass          "$R_HOME/packages/coding-agent" \
    "pnpm exec vitest run test/suite/bash-choppa-render.test.ts 2>&1"
emit vitest-fail          "$R_HOME/packages/ai" \
    "pnpm exec vitest run test/tokens.test.ts 2>&1 | tail -60"
emit vitest-list          "$R_HOME/packages/coding-agent" \
    "pnpm exec vitest list test/suite/bash-choppa-render.test.ts 2>&1"
emit pnpm-check-biome     "$R_HOME"       "pnpm exec biome check . 2>&1 | tail -200"
emit pnpm-install-dry     "$R_HOME"       "pnpm install --ignore-scripts 2>&1 | tail -40"
emit tsc-harness          "$R_HOME"       "pnpm exec tsc --noEmit -p packages/tui 2>&1 | head -60"
emit npm-ls-r            "$R_HOME"       "npm ls --depth=0 2>&1 | head -60"

# ---------------------------------------------------------------- python
emit pytest-ragu          "$HOME/src/ragu" "python3 -m pytest -q 2>&1 | tail -60"
emit pytest-collect-ans   "$ANSIBLE"       "python3 -m pytest --collect-only -q 2>&1 | tail -60"
emit pip-list             "$ANSIBLE"       "python3 -m pip list 2>&1 | head -60"

# ---------------------------------------------------------------- C / C++
emit gpp-fsyntax-llama    "$LLAMA"  "g++ -fsyntax-only -Iinclude -Icommon -Iggml/include -std=c++17 -fsyntax-only llama.cpp 2>&1 | head -60"
emit gpp-syntax-tod       "$TOD"    "g++ -fsyntax-only -x c++ /dev/null 2>&1 | head -20"
emit shellcheck-scripts   "$R_HOME" "shellcheck packages/coding-agent/scripts/git-guard/*.sh 2>&1 | head -40"
emit cmake-configure-tod  "$TOD"    "cmake --version 2>&1 | head -20"

# ---------------------------------------------------------------- auto-detect fodder
emit progress-nsys-export  "$CHOPPA_HOME" "cat tests/fixtures/nsys-export-events-from-session.txt"
emit progress-nsys-profile "$CHOPPA_HOME" "cat tests/fixtures/nsys-profile-smoke-from-session.txt"
emit vitest-flake-runs    "$CHOPPA_HOME" "cat tests/fixtures/vitest-repeated-failure-from-session.txt"
emit vitest-second-pass   "$CHOPPA_HOME" "cat tests/fixtures/vitest-failure-only-second-pass.txt"
emit ls-home              "$HOME"   "ls -la"
emit find-src             "$CHOPPA_HOME" "find src -name '*.rs' -exec wc -l {} +"
emit du-ansible           "$ANSIBLE" "du -ah . 2>/dev/null | sort -rh | head -60"
emit journal-ctl          "$HOME"   "systemctl --user list-units --type=service --all --no-pager 2>&1 | head -60"
emit ansible-playbook-h   "$ANSIBLE" "ansible-playbook --help 2>&1 | head -60"
emit df-disk              "$HOME"   "df -h"
emit journal-cargo        "$CHOPPA_HOME" "journalctl --user -n 200 --no-pager 2>&1 | head -100"

# ============================================================ round 2: the hard cases
# The first round is mostly small output, which choppa passes through untouched
# (auto_detect declines below 20 lines / 500 B). Whitespace tax is only
# observable on the large, indented, aligned, colourised outputs that actually
# reach the model, so the audit corpus needs those specifically.

WORK="$HOME/work/choppa-corpus-scratch"
mkdir -p "$WORK"

# A deliberately broken translation unit: gives g++/gcc a real diagnostic
# block with source excerpts, caret rulers, and indented "from here" context.
# Written to ~/work, never to a project.
cat >"$WORK/broken.cc" <<'EOF'
#include <string>
int main() {
    std::string s = "x"
    int unused = 42
    return 0
}
EOF
cat >"$WORK/also-broken.cc" <<'EOF'
#include <vector>
struct S { int a; };
int f(S s) { return s.b; }
template<typename T> T g(T t) { return t; }
EOF

cat >"$WORK/indent-heavy.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [ "$1" = "x" ]; then
    echo "one"
        echo "two"
  for i in 1 2 3; do
  echo "$i"
      done
fi
[ -z "$2" ] && echo "unset"
which   nonexistent-command-xyz
EOF

emit gpp-errors-synthetic  "$WORK"   "g++ -std=c++17 -c broken.cc -o /dev/null 2>&1; g++ -std=c++17 -c also-broken.cc -o /dev/null 2>&1"
emit gpp-warnings-llama     "$LLAMA" "g++ -fsyntax-only -Iinclude -Icommon -Iggml/include -std=c++17 llama.cpp 2>&1 | head -120"
emit shellcheck-synthetic  "$WORK"   "shellcheck indent-heavy.sh 2>&1"
emit cargo-build-recompile "$CHOPPA_HOME" "touch src/filters/*.rs src/*.rs && cargo build --release 2>&1"
emit cargo-build-tod-rebuild "$TOD"   "touch crates/*/src/*.rs 2>/dev/null; cargo build --workspace --release 2>&1 | tail -200"
emit git-log-llama          "$LLAMA"  "git log -60"
emit git-diff-r-full        "$R_HOME" "git diff HEAD 2>&1 | head -400"
emit git-status-todos-full  "$HOME/.todos" "git status 2>&1 | head -5"
emit tsc-r-full             "$R_HOME" "pnpm exec tsc --noEmit 2>&1 | head -200"
emit biome-r-warn           "$R_HOME" "pnpm exec biome check packages 2>&1 | head -200"
emit vitest-r-failures      "$R_HOME/packages/coding-agent" \
    "pnpm exec vitest run test/suite/compaction-presets.test.ts 2>&1 | head -200"
emit vitest-r-nofilter      "$R_HOME/packages/coding-agent" \
    "pnpm exec vitest run test/nonexistent-path-xyz.test.ts 2>&1 | head -60"
emit journal-json           "$HOME"   "systemctl --user list-units --type=service --all --no-pager -o json 2>&1 | head -200"
emit pip-freeze             "$ANSIBLE" "python3 -m pip freeze 2>&1 | head -80"
emit pytest-ragu-verbose    "$HOME/src/ragu" "python3 -m pytest -v 2>&1 | head -120"
emit ls-recursive-ansible   "$ANSIBLE" "ls -laR roles 2>&1 | head -300"
emit cargo-tree-tod         "$TOD"    "cargo tree --workspace 2>&1 | head -150"
emit df-inodes              "$HOME"   "df -hi"
emit ss-netstat             "$HOME"   "ss -tulpn 2>&1 | head -60"
emit env-dump               "$HOME"   "env | sort | head -120"
emit sshd-log               "$HOME"   "journalctl -u sshd -n 200 --no-pager 2>&1 | head -150"
emit pacman-q               "$HOME"   "pacman -Q 2>&1 | head -200"
emit cargo-metadata-tod     "$TOD"    "cargo metadata --format-version 1 --no-deps 2>&1 | head -40"

echo
echo "corpus: $(wc -l <"$MANIFEST") samples, $(du -sh "$CORPUS" | cut -f1)"

# ============================================================ round 3: colour
# The first two rounds captured everything through a pipe, so no tool emitted
# escape sequences and the audit's `ansi_bytes` column was structurally zero.
# That is a gap in the measurement, not evidence that choppa handles colour --
# a corpus that never contains an escape sequence cannot test escape handling.
# Every sample below forces colour on explicitly.

COLOR_DIR="$HOME/work/choppa-corpus-scratch"
mkdir -p "$COLOR_DIR"
printf 'one\ntwo\nthree\n' >"$COLOR_DIR/color-a.txt"
printf 'one\nTWO\nthree\n' >"$COLOR_DIR/color-b.txt"
printf 'int main() { return zzz; }\n' >"$COLOR_DIR/color.cc"

emit color-vitest-pass   "$R_HOME/packages/coding-agent" \
    "FORCE_COLOR=1 pnpm exec vitest run test/suite/bash-choppa-render.test.ts 2>&1 | head -80"
emit color-vitest-fail   "$R_HOME/packages/coding-agent" \
    "FORCE_COLOR=1 pnpm exec vitest run test/suite/definitely-missing.test.ts 2>&1 | head -60"
emit color-ls            "$COLOR_DIR" "ls --color=always -la"
emit color-grep          "$COLOR_DIR" "grep --color=always -n two color-a.txt color-b.txt"
emit color-diff          "$COLOR_DIR" "diff --color=always -u color-a.txt color-b.txt"
emit color-gpp           "$COLOR_DIR" "g++ --color=always -std=c++17 -c color.cc -o /dev/null 2>&1"
emit color-cargo         "$CHOPPA_HOME" "CARGO_TERM_COLOR=always cargo build --release 2>&1 | head -60"
emit color-cargo-clippy  "$CHOPPA_HOME" "CARGO_TERM_COLOR=always cargo clippy 2>&1 | head -80"
emit color-bash-builtin  "$COLOR_DIR" "ls --color=always -la | head -20; echo; printf 'plain\n'"

echo
echo "final corpus: $(wc -l <"$MANIFEST") samples, $(du -sh "$CORPUS" | cut -f1)"
