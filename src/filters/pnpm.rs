use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_PNPM_PACKAGES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Packages:\s*\+(\d+)").expect("literal pattern for re_pnpm_packages")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_PNPM_WARN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^WARN|warn").expect("literal pattern for re_pnpm_warn"));

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_PNPM_ERR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^ERR|ERROR").expect("literal pattern for re_pnpm_err"));

fn looks_like_pnpm_install_output(output: &str) -> bool {
    output.contains("Packages:")
        || output.contains("Progress:")
        || output.contains("WARN")
        || output.contains("ERROR")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_pnpm_install_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    let mut package_count = String::new();
    let mut warnings = 0;
    let mut errors = Vec::new();

    for line in &lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(caps) = RE_PNPM_PACKAGES.captures(trimmed) {
            package_count = caps[1].to_string();
            continue;
        }
        if RE_PNPM_ERR.is_match(trimmed) {
            errors.push(trimmed.to_string());
            continue;
        }
        if RE_PNPM_WARN.is_match(trimmed) {
            warnings += 1;
            continue;
        }
    }

    let mut out = String::new();
    if !package_count.is_empty() {
        out.push_str(&format!("added {package_count} packages"));
    }

    for e in &errors {
        out.push_str(&format!("\n{e}"));
    }
    if warnings > 0 {
        out.push_str(&format!("\n{warnings} warnings"));
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}
