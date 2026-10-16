# Choppa Integration with OpenCode v2

This document records the working integration of **Choppa** (terminal output
compression) into **OpenCode v2** (pacman build, `v2.0.29`) on Arch Linux, so
future work can reproduce, extend, and maintain it.

Related plan-of-record:
`~/.todos/choppa/ACTIONABLE-2026-10-16-choppa-integration-into-opencode.md`

Related prior art: `~/.todos/archive/get-to-the-choppa.md`
(shell-pool daemon approach for `r`), and `~/.todos/infrastructure/choppa-wasm.md`.

---

## What this integration does

OpenCode exposes a V2 plugin hook API. The plugin below registers
`ctx.tool.hook("execute.after")`, and whenever the `shell` tool finishes
successfully:

1. Reads `event.input.command` and the tool's text output.
2. Skips trivial commands, tiny output (< 256 chars), and known passthrough
   cases.
3. Runs `choppa-cli "<command>"` with the tool output on stdin.
4. Replaces both `result.output.output` and `result.content[0].text` only if
   the compressed result is nonempty and strictly shorter than the original.
5. Records `result.metadata.choppa` with from/to byte counts.

If `choppa-cli` is missing, fails, times out (5s), or cannot improve the
output, the original output is left untouched.

**Verified result:** `git status` went from 1280 to 949 bytes and the model
saw the compressed `git_status` summary. Graceful fallback verified by removing
`choppa-cli` from `PATH`.

---

## Prerequisites

- OpenCode v2 installed (`opencode --version`).
- Choppa built:

```bash
cd ~/src/choppa
cargo build --release
```

- `choppa-cli` reachable on `PATH` (symlink or copy):

```bash
ln -sf ~/src/choppa/target/release/choppa-cli ~/.local/bin/choppa-cli
command -v choppa-cli
choppa-cli --help
```

Notes:

- `choppa-cli` takes a **single quoted command string** as its argument and
  reads from stdin:
  `some-output | choppa-cli "git status"`.
- Do not use `--stats` in the plugin; it writes metadata to stderr that is not
  needed and can add noise.

---

## File layout

```
~/.config/opencode/opencode.json
~/.opencode/plugins/choppa/index.ts
~/.local/bin/choppa-cli -> ~/src/choppa/target/release/choppa-cli
```

---

## 1. Enable the plugin in OpenCode config

`~/.config/opencode/opencode.json`:

```jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "plugins": ["/home/kade/.opencode/plugins/choppa"]
}
```

Keep this minimal; unrelated OpenCode settings live elsewhere.

---

## 2. Plugin implementation

`~/.opencode/plugins/choppa/index.ts`:

```ts
import { Plugin } from "@opencode/plugin"
import { spawnSync } from "node:child_process"
import { appendFileSync } from "node:fs"

const LOG = "/tmp/opencode-choppa.log"
const THRESHOLD = 256
const TIMEOUT_MS = 5000
const SKIP_PREFIXES = ["echo ", "printf ", "pwd", "cd ", "true", "false"]

function log(obj: unknown) {
  try {
    appendFileSync(LOG, `${new Date().toISOString()} ${JSON.stringify(obj).slice(0, 2000)}\n`)
  } catch {}
}

function shouldSkip(command: string): boolean {
  const c = command.trim().toLowerCase()
  return SKIP_PREFIXES.some((p) => c === p.trim() || c.startsWith(p))
}

function hasBinaryOrReplacementIssues(text: string): boolean {
  return text.includes("\u0000") || text.includes("\uFFFD")
}

function runChoppa(command: string, input: string): { ok: boolean; output: string } {
  try {
    const res = spawnSync("choppa-cli", [command], {
      input,
      encoding: "utf8",
      timeout: TIMEOUT_MS,
      maxBuffer: 10 * 1024 * 1024,
    })
    if (res.error || res.status !== 0) {
      return { ok: false, output: input }
    }
    const out = (res.stdout ?? "").toString()
    if (!out || out.trim() === "" || out.length >= input.length) {
      return { ok: false, output: input }
    }
    if (hasBinaryOrReplacementIssues(input)) {
      return { ok: false, output: input }
    }
    return { ok: true, output: out }
  } catch {
    return { ok: false, output: input }
  }
}

export default Plugin.define({
  id: "choppa",
  async setup(ctx) {
    log({ setup: "ok", version: (ctx as any)?.app?.version })

    await ctx.tool.hook("execute.after", (event: any) => {
      log({ hook: "after", tool: event?.tool, status: event?.status })
      if (event?.tool !== "shell" || event?.status !== "completed") return
      try {
        const command = typeof event?.input?.command === "string" ? event.input.command : ""
        if (!command || command.trim() === "") { log({ skip: "no-command" }); return }
        if (shouldSkip(command)) { log({ skip: "skip-prefix", command }); return }

        const result = event.result
        const originalOutputText =
          typeof result?.output?.output === "string" ? result.output.output : ""
        const originalContentText =
          Array.isArray(result?.content) && typeof result.content[0]?.text === "string"
            ? result.content[0].text
            : ""

        const source = originalOutputText || originalContentText
        if (!source || source.length < THRESHOLD) {
          log({ skip: "short", len: source?.length ?? 0 })
          return
        }

        const { ok, output } = runChoppa(command, source)
        if (!ok) {
          log({ skip: "not-better", from: source.length })
          return
        }

        if (typeof result.output === "object" && result.output) {
          result.output.output = output
          result.output.truncated = !!result.output.truncated
        }
        if (Array.isArray(result.content) && result.content[0]) {
          result.content[0].text = output
        }
        result.metadata = { ...(result.metadata ?? {}), choppa: { compressed: true, from: source.length, to: output.length } }
        log({ compressed: true, from: source.length, to: output.length, command: command.slice(0, 120) })
      } catch (e) {
        log({ error: String(e) })
      }
    })
  },
})
```

---

## Important OpenCode specifics

- OpenCode's bash-equivalent tool is named **`shell`**, not `bash`.
  Filtering on `"bash"` will silently do nothing.
- The result object has this shape (from the probe):
  - `result.output`: `{ exit, truncated, output, status }`
  - `result.content`: `[{ type: "text", text }]`
  - `result.metadata`
- Mutate **both** `output.output` and `content[0].text` so the model context and
  TUI stay consistent.
- `execute.after` runs in plugin registration order; later plugins see earlier
  mutations.

---

## Testing

### Manual end-to-end

```bash
rm -f /tmp/opencode-choppa.log
opencode run --standalone --auto --model opencode/cat-jam-free \
  "Use bash tool to run exactly: git status"
cat /tmp/opencode-choppa.log
```

Expected: a `compressed: true, from: ..., to: ...` entry and model reply using
the compressed summary.

### Test a heavier payload

```bash
opencode run --standalone --auto --model opencode/cat-jam-free \
  "Use bash tool to run exactly: find . -maxdepth 3 -type f"
```

### Graceful fallback (missing binary)

```bash
rm -f /tmp/opencode-choppa.log
PATH=/usr/bin:/bin opencode run --standalone --auto --model opencode/cat-jam-free \
  "Use bash tool to run exactly: git status"
cat /tmp/opencode-choppa.log
```

Expected: no `compressed: true` entry; raw output preserved.

### Unit-style CLI checks

```bash
cd ~/src/choppa
git status | choppa-cli "git status"
printf '...' | choppa-cli --stats "some command"
```

---

## Choppa safety guarantees relied on

- `Compressor::compress` returns `None` when no filter matches; `choppa-cli`
  prints the original input in that case.
- Plugin also enforces: empty result, no improvement, binary/replacement
  characters (`\u0000`, `\uFFFD`) -> passthrough.
- Do not compress on `status !== "completed"`. Error output is usually already
  compact and diagnostically important.

---

## Known limitations

- OpenCode may truncate output before the plugin sees it (`result.output.truncated`);
  compression happens on the truncated text, not the full command output.
  Consider OpenCode core integration later if full pre-truncation compression
  is needed (see remaining work).
- `git log --oneline` is currently treated as `auto_detect` and barely shrinks;
  add/extend git filters if first-class support is desired.
- Plugin logs to `/tmp/opencode-choppa.log`; rotate or remove logging for
  production if desired.
- Tool name is OpenCode-specific. Other integrations (r/work-pool) used
  different mechanisms.

---

## Remaining work (see todo for checkboxes)

1. Project-local vs global plugin placement decision; currently global
   (`~/.opencode/plugins/choppa`).
2. Add plugin options/storage for `enabled`, `threshold`, `skipCommands`, `mode`.
3. Add a small report command or command transform summarizing compression
   savings per session.
4. Reuse shell-pool daemon when present (socket auto-detect) to avoid per-call
   process spawn (Phase 2).
5. Compile Choppa to WASM and call in-process (Phase 3; `choppa-wasm.md`).
6. Update `choppa-adoption-main-actionable.md` success criteria when Phase 2/3
   land.
7. Harden binary-output handling using lessons from
   `r-harness/ACTIONABLE-2026-10-04-binary-tool-output-reaches-foxes.md`.
8. Track per-filter effectiveness for OpenCode corpus and adjust filters where
   output grows.
9. Decide on OpenCore (core) integration if pre-truncation compression proves
   necessary.

When updating, keep this document and the todo in sync.
