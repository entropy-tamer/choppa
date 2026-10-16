# Choppa Integration with Hermes Agent

This document records the working integration of **Choppa** (terminal output
compression) into **Hermes Agent** on Arch Linux, so future work can reproduce,
extend, and maintain it without rediscovering the seams.

Companion plan: `~/.todos/hermes-agent/ACTIONABLE-2026-10-16-choppa-hermes-integration.md`
Companion adoption tracker: `~/.todos/choppa/choppa-adoption-main-actionable.md`
Related OpenCode write-up: `docs/opencode-integration.md`

---

## What this integration does

Hermes exposes a `transform_terminal_output` lifecycle hook. The `choppa` user
plugin registers that hook and, whenever the `terminal` tool produces foreground
output:

1. Skips trivial output (fewer than 400 chars) and oversized output (> 2 MB).
2. Runs the `choppa` CLI with the originating `command` as its argv and the tool
   output on stdin.
3. Returns the compressed text only when it is nonempty and strictly shorter than
   the original.
4. Honors `CHOPPA_DISABLE` and `CHOPPA_BIN`.
5. Fails open on missing binary, timeout (3s), nonzero exit, decode errors, or
   no improvement, leaving the original output untouched.

**Verified result:** a representative `git status` payload compressed from
353 -> 139 bytes (ratio 0.39, filter `git_status`).

---

## Prerequisites

- Hermes Agent installed and runnable (`hermes --version`).
- Choppa built:

```bash
cd ~/src/choppa
cargo build --release
```

- `choppa` (or `choppa-cli`) reachable on `PATH`:

```bash
ln -sf ~/src/choppa/target/release/choppa-cli ~/.local/bin/choppa
ln -sf ~/src/choppa/target/release/choppa-cli ~/.local/bin/choppa-cli
command -v choppa
choppa --help
```

Notes:

- The CLI takes a **single quoted command string** as its argument and reads
  output from stdin:
  `some-output | choppa "git status"`.
- Choppa returns the original input unchanged when no filter matches; the
  plugin additionally enforces nonempty + strictly shorter before replacing.

---

## File layout

```
~/.hermes/plugins/choppa/__init__.py
~/.hermes/plugins/choppa/plugin.yaml
~/.local/bin/choppa -> ~/src/choppa/target/release/choppa-cli
~/.local/bin/choppa-cli -> ~/src/choppa/target/release/choppa-cli
```

---

## 1. Install the plugin

Create the user plugin directory if needed, then add the two files below.

`~/.hermes/plugins/choppa/__init__.py`:

```python
from __future__ import annotations

import logging
import os
import subprocess
from typing import Any, Optional

logger = logging.getLogger(__name__)

_MIN_CHARS = 400
_MAX_OUTPUT_BYTES = 2 * 1024 * 1024
_TIMEOUT_S = 3

_TRUTHY = {"1", "true", "yes", "on"}


def _env_flag(name: str) -> bool:
    return os.environ.get(name, "").strip().lower() in _TRUTHY


def _choppa_bin() -> str:
    override = os.environ.get("CHOPPA_BIN", "").strip()
    if override:
        return override
    for cand in (
        os.path.expanduser("~/.local/bin/choppa"),
        os.path.expanduser("~/src/choppa/target/release/choppa-cli"),
    ):
        if os.path.isfile(cand) and os.access(cand, os.X_OK):
            return cand
    return "choppa"


def transform_terminal_output(
    command: Any = "",
    output: Any = "",
    returncode: Any = 0,
    task_id: str = "",
    env_type: str = "",
    tool_call_id: str = "",
    **kwargs: Any,
) -> Optional[str]:
    if _env_flag("CHOPPA_DISABLE"):
        return None
    if not isinstance(output, str) or len(output) < _MIN_CHARS:
        return None

    data = output.encode("utf-8", errors="replace")
    if len(data) > _MAX_OUTPUT_BYTES:
        return None

    cmd_str = command if isinstance(command, str) else ("" if command is None else str(command))

    try:
        proc = subprocess.run(
            [_choppa_bin(), cmd_str],
            input=data,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            timeout=_TIMEOUT_S,
        )
    except Exception as exc:
        logger.debug("choppa plugin: subprocess failed: %s", exc)
        return None

    if proc.returncode != 0 or not proc.stdout:
        return None

    try:
        compressed = proc.stdout.decode("utf-8", errors="replace")
    except Exception:
        return None

    if not compressed or len(compressed) >= len(output):
        return None
    return compressed


def register(ctx: Any) -> None:
    try:
        ctx.register_hook("transform_terminal_output", transform_terminal_output)
    except Exception as exc:
        logger.debug("choppa plugin: hook registration failed: %s", exc)
```

`~/.hermes/plugins/choppa/plugin.yaml`:

```yaml
name: choppa
version: "0.1.0"
description: "Compress terminal tool output with choppa before it reaches the model."
provides_hooks:
  - transform_terminal_output
```

---

## 2. Enable the plugin

```bash
hermes plugins enable choppa --no-allow-tool-override
hermes plugins list | grep -i choppa
```

Expected status: `enabled`.

Environment knobs:

- `CHOPPA_DISABLE=1` -- turn off compression without removing the plugin.
- `CHOPPA_BIN=/path/to/choppa-cli` -- override the binary location.
- Add `~/.local/bin` to `PATH` if `command -v choppa` fails.

---

## 3. Hermes-specific notes (important)

- The hook is named `transform_terminal_output`, **not** `transform_tool_result`.
  It receives `command`, `output`, `returncode`, `task_id`, `env_type`, and
  `tool_call_id`.
- The hook is invoked from
  `tools/terminal_tool_result.py::_apply_output_transform_hook`, and plugins
  are discovered from `~/.hermes/plugins` via `plugins/plugin_loader.py`.
- Fail-open is mandatory: returning `None` preserves the original output.
- Mutating output after truncation: Hermes still applies head/tail truncation
  later, so compressed output can still be truncated if it remains very large.
- For background processes, the same seam applies via
  `tools/process_registry.py`.

---

## 4. Testing

### Manual CLI sanity

```bash
cd ~/src/choppa
printf 'On branch main\nmodified: src/lib.rs\n' | choppa "git status"
```

### Live Hermes check

Run a terminal-heavy task in Hermes, then inspect logs:

```bash
hermes logs
```

The compressed payload should be shorter than the raw command output while
preserving exit-code semantics.

### Fallback check

```bash
CHOPPA_DISABLE=1 hermes ...
# or
CHOPPA_BIN=/nonexistent hermes ...
```

Both should leave raw output unchanged.

### Plugin contract validation

```bash
hermes plugins doctor choppa
hermes plugins show choppa
```

---

## 5. Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| Plugin shows `not enabled` | Activation not persisted | `hermes plugins enable choppa --no-allow-tool-override` |
| `command -v choppa` empty | `~/.local/bin` not on PATH | export PATH or set `CHOPPA_BIN` |
| No compression observed | Output under 400 chars or no matching filter | Test with `git status`/`docker ps` payload |
| Compression hangs | Choppa binary stalled | Check `timeout 3`; test CLI directly |
| Output unchanged after edit | Plugin disabled or stale load | Restart Hermes after enabling |

---

## Remaining work

See `~/.todos/choppa/` and `~/.todos/hermes-agent/` for the tracked follow-ups:

- Validate with `hermes plugins doctor choppa` on clean `HERMES_HOME`.
- Add optional config keys (`enabled`, `threshold`, `timeout`) if a Hermes
  config schema is desired.
- Evaluate compression of background-process output via
  `tools/process_registry.py`.
- Track aggregate savings and per-filter hit rates.
- Evaluate pre-truncation compression if large outputs dominate context.
