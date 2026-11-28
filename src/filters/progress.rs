//! Progress-bar scrubber for payloads no named filter claimed.
//!
//! A single `nsys export` prints eighty-one bracketed frames joined on one
//! line. Every frame after the first is pure repetition, but the line around
//! them is not: it carries the event count, the sqlite path and the head of a
//! response body. Deleting the whole line is worse than leaving the bar alone,
//! so this module deletes only frames and keeps every other byte.
//!
//! The owner is `auto_detect`, not a named command filter. The capture that
//! motivated this arrived through `ssh …`, so a filter keyed on `nsys` would
//! never have been dispatched.

/// Disclosure phrase shared with `manifest` and the tests.
pub const COLLAPSE_NOTICE: &str = "progress frames collapsed";

struct Frame {
    start: usize,
    end: usize,
    percent: u32,
    filled: bool,
    // A frame cut in half by an earlier truncation marker.
    fragment: bool,
}

/// Find bracketed percent frames without a regex compiled per call.
///
/// A frame is `[` ... `]` with a `digits%` inside. `[1/1]` and
/// `[... 1533 chars truncated ...]` have no percent and are left as text.
fn find_frames(text: &str) -> Vec<Frame> {
    let bytes = text.as_bytes();
    let mut frames = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some(rel) = bytes[i + 1..].iter().position(|b| *b == b']')
        {
            let end = i + 1 + rel + 1;
            let inner = &text[i + 1..end - 1];
            if !inner.as_bytes().contains(&b'[')
                && let Some(percent) = percent_in(inner)
            {
                frames.push(Frame {
                    start: i,
                    end,
                    percent,
                    filled: inner.as_bytes().contains(&b'='),
                    fragment: false,
                });
                i = end;
                continue;
            }
        }
        i += 1;
    }
    frames
}

/// Halves of a frame left by an earlier truncation marker.
///
/// The real capture has `[===60%` at the end of one line and `][===80%…]`
/// at the start of another, with a `... chars truncated ...` marker between.
/// Both halves are frame material; leaving them would show two bars.
fn find_fragments(text: &str, complete: &[Frame]) -> Vec<Frame> {
    let mut out = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let overlaps = |a: usize, b: usize| complete.iter().any(|f| a >= f.start && b <= f.end);

        let trimmed = line.trim_start_matches([' ', '\t']);
        let lead = line.len() - trimmed.len();
        if trimmed.starts_with(']') && !overlaps(start + lead, start + lead + 1) {
            out.push(Frame {
                start: start + lead,
                end: start + lead + 1,
                percent: 0,
                filled: false,
                fragment: true,
            });
        }

        if let Some(open) = line.rfind('[') {
            let inner = &line[open + 1..];
            if !inner.contains(']')
                && let Some(percent) = percent_in(inner)
            {
                let a = start + open;
                let b = start + line.len();
                if !overlaps(a, b) {
                    out.push(Frame {
                        start: a,
                        end: b,
                        percent,
                        filled: false,
                        fragment: true,
                    });
                }
            }
        }
    }
    out
}

/// Last `digits%` inside a frame, from right to left.
fn percent_in(inner: &str) -> Option<u32> {
    let bytes = inner.as_bytes();
    for at in (0..bytes.len()).rev() {
        if bytes[at] != b'%' {
            continue;
        }
        let mut begin = at;
        while begin > 0 && bytes[begin - 1].is_ascii_digit() {
            begin -= 1;
        }
        if begin < at
            && let Ok(value) = inner[begin..at].parse::<u32>()
            && value <= 100
        {
            return Some(value);
        }
    }
    None
}

/// Collapse repeated progress frames, keeping all surrounding text.
///
/// Returns `None` for a payload that is not mostly frames. A runbook that
/// quotes one bar has two frames and a great deal of prose; rewriting it into
/// a progress report would repeat the fabrication defect the vitest guard
/// exists to prevent.
#[must_use]
pub fn compress(output: &str) -> Option<String> {
    let raw = crate::waste::strip_ansi(output);
    // Carriage returns are frame separators in a live TTY capture, not content.
    let text = if raw.contains('\r') {
        raw.replace('\r', "\n")
    } else {
        raw
    };

    let mut frames = find_frames(&text);
    let terminal = frames
        .iter()
        .any(|frame| frame.percent == 100 && frame.filled);
    if frames.len() < 2 && !terminal {
        return None;
    }
    frames.extend(find_fragments(&text, &frames));
    frames.sort_by_key(|frame| frame.start);
    let frame_bytes: usize = frames.iter().map(|f| f.end - f.start).sum();
    // A quoted bar has two frames and a lot of prose. A named progress line
    // such as `[1/1] [0% ...] smoke.nsys-rep` carries its label outside the
    // brackets, so it can be a minority of bytes while still being the bulk
    // of the payload; repeated frames are the second piece of evidence.
    let mostly_frames = frame_bytes * 2 >= text.len();
    let many_repeats = frames.len() >= 6 && frame_bytes * 3 >= text.len();
    if !mostly_frames && !many_repeats {
        return None;
    }

    // Prefer the completed frame: it is the one state the reader wants to see.
    let kept = frames
        .iter()
        .rposition(|frame| !frame.fragment && frame.percent == 100 && frame.filled)
        .or_else(|| {
            frames
                .iter()
                .rposition(|frame| !frame.fragment && frame.percent > 0)
        })?;
    let kept_text = &text[frames[kept].start..frames[kept].end];

    // Replace each frame in one pass and reinstate only the chosen one.
    // Everything between frames -- task labels, separators, the truncation
    // marker left by an earlier pass -- comes back unchanged.
    let mut skeleton = String::with_capacity(text.len());
    let mut cursor = 0;
    for (index, frame) in frames.iter().enumerate() {
        skeleton.push_str(&text[cursor..frame.start]);
        if index == kept {
            skeleton.push_str(kept_text);
        }
        cursor = frame.end;
    }
    skeleton.push_str(&text[cursor..]);

    let mut out = skeleton;
    let collapsed = frames.len().saturating_sub(1);
    if collapsed > 0 {
        out.push('\n');
        out.push_str(&format!(
            "[choppa: {collapsed} {COLLAPSE_NOTICE}; showing final state]\n"
        ));
    }
    if out.trim().is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_quoting_one_bar_is_declined() {
        let doc = "# Runbook\n\nA bar looks like `[1%   ][2%  ]`.\n\nProse.\n";
        assert!(compress(doc).is_none());
    }

    #[test]
    fn a_truncated_run_does_not_claim_success() {
        let raw = "[==5%    ][===10%  ]\n";
        let out = compress(raw).expect("two frames qualify");
        assert!(out.contains("10%"), "{out}");
        assert!(!out.contains("100%"), "{out}");
    }
}
