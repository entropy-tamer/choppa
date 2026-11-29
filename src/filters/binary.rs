use std::fmt::Write as _;

pub const FILTER_NAME: &str = "binary_view";

const WINDOW_BYTES: usize = 256;
const LINE_BYTES: usize = 16;
const MIN_STRING_LEN: usize = 4;
const MAX_STRINGS: usize = 12;

/// Why a payload was claimed as binary. Empty for text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryReason {
    Nul,
    InvalidUtf8,
    ControlRatio,
}

impl BinaryReason {
    fn label(self) -> &'static str {
        match self {
            Self::Nul => "nul bytes",
            Self::InvalidUtf8 => "invalid utf-8",
            Self::ControlRatio => "control bytes",
        }
    }
}

/// Decide whether raw bytes deserve a hex view instead of text compaction.
///
/// NUL is decisive: a text tool that emits it is showing binary bytes even when
/// every other byte is printable. Invalid UTF-8 is decisive for the same reason.
/// A high control-byte ratio catches bincode-ish payloads that happen to avoid
/// NUL without treating an ANSI-coloured build log as binary.
#[must_use]
pub fn reasons(bytes: &[u8]) -> Vec<BinaryReason> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if bytes.contains(&0) {
        out.push(BinaryReason::Nul);
    }
    if std::str::from_utf8(bytes).is_err() {
        out.push(BinaryReason::InvalidUtf8);
    }
    // ESC opens an ANSI colour sequence. Counting it as a control byte made
    // `vitest5-fail.txt` (6.9% ESC) and `vitest-truncated-fail.txt` (10% ESC)
    // binary, so the vitest filter never ran and its failure summary reached
    // the model as a hex dump. The rest of a CSI sequence is printable, so
    // excluding ESC is enough to leave real NUL-free binary payloads alone.
    let controls = bytes
        .iter()
        .filter(|byte| {
            **byte < 0x20 && **byte != b'\n' && **byte != b'\r' && **byte != b'\t' && **byte != 0x1b
        })
        .count();
    if controls as f64 / bytes.len() as f64 > 0.02 {
        out.push(BinaryReason::ControlRatio);
    }
    out
}

#[must_use]
pub fn render(bytes: &[u8], command: &str, redactions: usize, why: &[BinaryReason]) -> String {
    let labels = why
        .iter()
        .map(|reason| reason.label())
        .collect::<Vec<_>>()
        .join(", ");
    let mut out = String::new();
    let _ = writeln!(
        out,
        "binary view: {command} — {} bytes ({})",
        bytes.len(),
        if labels.is_empty() {
            "binary payload"
        } else {
            &labels
        }
    );
    if redactions > 0 {
        let _ = writeln!(
            out,
            "redactions: {redactions} (offsets below are post-redaction)"
        );
    }

    if bytes.len() <= WINDOW_BYTES {
        write_hex_lines(&mut out, bytes, 0);
    } else {
        let half = WINDOW_BYTES / 2;
        write_hex_lines(&mut out, &bytes[..half], 0);
        let _ = writeln!(out, "... {} bytes omitted ...", bytes.len() - WINDOW_BYTES);
        write_hex_lines(&mut out, &bytes[bytes.len() - half..], bytes.len() - half);
    }

    let strings = printable_runs(bytes);
    if strings.is_empty() {
        let _ = writeln!(out, "strings: none");
    } else {
        let _ = writeln!(out, "strings:");
        for (offset, run) in strings {
            let _ = writeln!(out, "  {offset:08x}: {run}");
        }
    }
    out
}

include!("binary_helpers.rs");
