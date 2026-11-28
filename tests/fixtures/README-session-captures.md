# Session-derived fixtures

Four payloads copied verbatim from v3 session tool results. The role lives at
`record.message.role`, the tool at `record.message.toolName`, and the text at
`record.message.content[i].text`.

- `nsys-export-events-from-session.txt` — 7,327 bytes, session `2026-11-28T16-38-14-019Z_01a22305-8503-7962-8807-e909c2e5e83b.jsonl`, tool result `c1f2b9c9`. Eighty joined bracketed frames on one line; the current compressor leaves all of them.
- `nsys-profile-smoke-from-session.txt` — 920 bytes, same session, tool result `4183aabe`. Repeated named `[1/1] [n%] smoke.nsys-rep` frames beside a loader error and a `Generated:` path; unchanged by the current compressor.
- `vitest-failure-only-second-pass.txt` — 1,425 bytes, session `2026-09-28T13-23-16-636Z_01a0e82f-1c1b-7e27-b753-ea51d1d33454.jsonl`, tool result `f679d966`. Already carries a `... 4 lines hidden ...` marker from an earlier compression pass.
- `vitest-repeated-failure-from-session.txt` — 1,708 bytes, 32 lines. Reconstructed from the visible lines of that same tool result, restoring the assertion, diff pair, and frame elided in each run. Not a verbatim capture; the name says so.

Home paths in the captured text are neutralised; the session IDs and tool result IDs record provenance without pointing at a local checkout. The extraction and reconstruction recipes were scratch scripts, not durable tooling.
