"""Derive a redacted choppa fixture from one raw session tool result.

Provenance lives in the fixture; the payload does not. The script never prints
record content. It is deliberately self-contained so a fresh checkout does not
need the foxtools tree to reproduce a fixture.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re

_PATTERNS = (
    re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----"),
    re.compile(r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]+"),
    re.compile(r"(?i)\b(api[_-]?key|password|passwd|secret|token)\s*[:=]\s*[\"']?[^\s\"',}]+"),
    re.compile(r"(?i)\b(set-cookie|cookie)\s*:\s*[^\n]+"),
    re.compile(r"(?<![A-Za-z0-9+/])[A-Za-z0-9+/]{400,}={0,2}"),
)
_HOME = re.compile(r"/home/[a-z0-9_-]+")
_MESH = re.compile(r"10\.(?:66\.66|[0-9]{1,3}\.[0-9]{1,3})\.[0-9]{1,3}")


def redact(text: str) -> str:
    for pattern in _PATTERNS:
        text = pattern.sub("[REDACTED]", text)
    text = _HOME.sub("<home>", text)
    return _MESH.sub("<internal-ip>", text)


def load_payload(session: pathlib.Path, tool_id: str, tool_name: str) -> tuple[str, int]:
    with session.open("r", encoding="utf-8", errors="replace") as handle:
        for line_no, line in enumerate(handle, 1):
            if tool_id not in line:
                continue
            record = json.loads(line)
            message = record.get("message") or {}
            if message.get("toolCallId") != tool_id or message.get("toolName") != tool_name:
                continue
            for part in message.get("content") or []:
                text = part.get("text")
                if isinstance(text, str) and text:
                    return redact(text), line_no
    raise SystemExit(f"tool result not found: {tool_name} {tool_id}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--session", required=True, type=pathlib.Path)
    parser.add_argument("--tool-id", required=True)
    parser.add_argument("--tool-name", required=True)
    parser.add_argument("--out", required=True, type=pathlib.Path)
    parser.add_argument("--note", required=True)
    args = parser.parse_args()

    payload, line_no = load_payload(args.session, args.tool_id, args.tool_name)
    fixture = {
        "source_session": args.session.name,
        "source_line": line_no,
        "tool": args.tool_name,
        "tool_call_id": args.tool_id,
        "note": args.note,
        "text": payload,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(fixture, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
