use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_PROGRESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\[\s*(\d+)%\]\s+(Building|Linking|Generating)\s+(\w+)\s+object\s+(.+)$")
        .expect("literal pattern for re_progress")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?):(\d+):(\d+):\s+(error|warning):\s*(.+)$")
        .expect("literal pattern for re_error")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_LINK_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(.+?): error: (.+)$").expect("literal pattern for re_link_error")
});

/// cmake's OWN diagnostics, which are not compiler diagnostics.
///
/// `RE_ERROR` matches `file:line:col: error: msg`, which is what the compiler
/// emits. A configure-phase failure is reported by cmake itself as
///
/// ```text
/// CMake Error at CMakeLists.txt:42 (message):
///   Could NOT find Vulkan (missing: Vulkan_LIBRARY)
/// ```
///
/// which no other pattern here matched, so the filter collected nothing and
/// returned `None` -- and the configure error, the entire reason the user ran
/// cmake, went to the model through `auto_detect`'s first-five/last-five window.
/// The following indented lines are the message body; they are picked up as a
/// continuation of the preceding `CMake Error at` header.
static RE_CMAKE_DIAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^CMake\s+(Error|Warning)\s+at\s+(.+?):(\d+)")
        .expect("literal pattern for re_cmake_diag")
});

fn looks_like_cmake_build(output: &str) -> bool {
    // The previous guard required a literal `[` plus one of `%]`/`Building`/
    // `Linking`/`error:`/`warning:`. That only matches the *build* phase of
    // cmake --build, which prints `[ 50%] Building CXX object ...`. The
    // configure phase, which is where `CMake Error at ...` comes from, prints
    // `-- Configuring done` with no bracket at all, and a configure failure
    // therefore fell through to auto_detect with the error discarded.
    // Measured 2026-09-27: a 5.5 KB configure-failure payload never reached
    // this filter.
    output.contains("[100%] Building")
        || output.contains("] Building ")
        || output.contains("] Linking ")
        || output.contains("CMake Error")
        || output.contains("CMake Warning")
        || output.contains("-- Configuring done")
        || output.contains("-- Generating done")
        || output.contains("-- Build files have been written to")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cmake_build(trimmed) {
        return None;
    }

    // Pattern: [  1%] Building CXX object ... or [ 99%] Linking CXX executable ...

    let mut progress_lines = 0;
    let mut last_progress = String::new();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    // True while inside the indented body of a `CMake Error at` block.
    // `None` means "no previous line", which is not the same as "the previous
    // line was not a diagnostic" — the distinction is load-bearing for the
    // continuation branch, and modelling it as `None` keeps clippy from
    // observing that the initial value is dead.
    let mut last_cmake_diag: Option<bool> = None;

    for line in output.lines() {
        // Indentation is meaningful for cmake's own diagnostic blocks, so the
        // RAW line has to be tested for leading whitespace. An earlier version
        // tested `trimmed`, which by definition never starts with a space, so
        // the message body was never appended and the filter emitted a bare
        // `CMakeLists.txt:42 Error:` with the reason missing.
        let indented = line.starts_with(' ') || line.starts_with('\t');
        let trimmed = line.trim();
        // `was_diag` is the PREVIOUS line's state; `last_cmake_diag` becomes
        // this line's. Using this line's own value made the continuation
        // branch unreachable for an indented line, because the flag was
        // recomputed to `!indented && ...` which is false for exactly the
        // lines that are continuations.
        let was_diag = last_cmake_diag.unwrap_or(false);
        last_cmake_diag = Some(!indented && RE_CMAKE_DIAG.is_match(trimmed));
        if trimmed.is_empty() {
            continue;
        }

        if let Some(caps) = RE_PROGRESS.captures(trimmed) {
            progress_lines += 1;
            let pct = caps.get(1).map(|m| m.as_str()).unwrap_or("0");
            let action = caps.get(2).map(|m| m.as_str()).unwrap_or("Building");
            let lang = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let target = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            last_progress = format!("[{pct}%] {action} {lang} {target}");
        } else if let Some(caps) = RE_ERROR.captures(trimmed) {
            let file = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            let line = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let sev = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            let msg = caps.get(5).map(|m| m.as_str()).unwrap_or("");
            if sev == "error" {
                errors.push(format!("{file}:{line} error: {msg}"));
            } else {
                warnings.push(format!("{file}:{line} warning: {msg}"));
            }
        } else if let Some(caps) = RE_LINK_ERROR.captures(trimmed) {
            errors.push(format!(
                "linker error: {}",
                caps.get(2).map(|m| m.as_str()).unwrap_or("")
            ));
        } else if let Some(caps) = RE_CMAKE_DIAG.captures(trimmed) {
            let kind = caps.get(1).map(|m| m.as_str()).unwrap_or("Error");
            let file = caps.get(2).map(|m| m.as_str()).unwrap_or("");
            let line_no = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let entry = format!("{file}:{line_no} {kind}:");
            if kind == "Error" {
                errors.push(entry);
            } else {
                warnings.push(entry);
            }
            // The following indented lines are the reason. Keep them.
            let slot = if kind == "Error" {
                errors.last_mut()
            } else {
                warnings.last_mut()
            };
            if let Some(slot) = slot {
                if let Some(msg) = caps.get(4).map(|m| m.as_str()).filter(|m| !m.is_empty()) {
                    slot.push(' ');
                    slot.push_str(msg);
                }
            }
        } else if was_diag && indented {
            // Continuation of the preceding `CMake Error at` block. Appended to
            // whichever bucket that header went into, so the reason travels
            // with the diagnostic.
            let body = trimmed;
            if let Some(slot) = errors.last_mut().or_else(|| warnings.last_mut()) {
                slot.push(' ');
                slot.push_str(body);
            }
            continue;
        }
    }

    if progress_lines == 0 && errors.is_empty() && warnings.is_empty() {
        return None;
    }

    let mut out = String::new();
    if progress_lines > 0 {
        out.push_str(&format!(
            "cmake: {progress_lines} steps, last: {last_progress}\n"
        ));
    }
    if !errors.is_empty() {
        out.push_str("  Errors:\n");
        for e in errors.iter().take(10) {
            out.push_str(&format!("    {e}\n"));
        }
        if errors.len() > 10 {
            out.push_str(&format!("    ... {} more errors\n", errors.len() - 10));
        }
    }
    if !warnings.is_empty() {
        out.push_str("  Warnings:\n");
        for w in warnings.iter().take(10) {
            out.push_str(&format!("    {w}\n"));
        }
        if warnings.len() > 10 {
            out.push_str(&format!("    ... {} more warnings\n", warnings.len() - 10));
        }
    }

    Some(out)
}
