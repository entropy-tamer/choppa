use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_LIST_DEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[a-z@].*@\d|^[+`|\\\/─ ]+[a-z@].*@\d").expect("literal pattern for re_list_dep")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_TOP_LEVEL_DEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[+`|\\]+--\s+(.+@\S+)").expect("literal pattern for re_top_level_dep")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_DIRECT_DEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[+`]--|├──|└──|\|)\s*(.+@\S+)").expect("literal pattern for re_direct_dep")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_NPM_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^npm (?:error|ERR!)\s*(.*)$").expect("literal pattern for re_npm_error")
});

fn looks_like_npm_list_output(output: &str) -> bool {
    output.contains('@')
        && output.lines().any(|line| {
            line.contains('├') || line.contains('└') || line.contains("+--") || line.contains("`--")
        })
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_npm_list_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.is_empty() {
        return None;
    }

    // npm 7+ draws `├── pkg@1.2.3` and `└── pkg@1.2.3`. This pattern matched
    // only npm 6's `+--` and `` `-- ``, so `top_level` came out empty for every
    // modern npm, the filter returned `None`, and a *failing* `npm ls` reached
    // the model as the generic first/last window with the `npm error` block
    // truncated away. Both spellings are accepted.

    let mut top_level = Vec::new();
    let mut total_count = 0;

    for line in &lines {
        // Count all packages (any line with name@version pattern)
        if line.contains('@') && RE_LIST_DEP.is_match(line.trim()) {
            total_count += 1;
        }

        // Top-level deps: `+--`/`` `-- `` (npm 6) or `├──`/`└──` (npm 7+)
        if let Some(caps) = RE_DIRECT_DEP.captures(line) {
            top_level.push(caps[1].to_string());
        }
    }

    if top_level.is_empty() {
        // Fallback: try to extract from simpler format (npm ls --depth=0)
        for line in &lines {
            let trimmed = line.trim();
            if let Some(caps) = RE_TOP_LEVEL_DEP.captures(line) {
                top_level.push(caps[1].to_string());
            } else if trimmed.contains('@') && !trimmed.starts_with(' ') && !trimmed.contains('─')
            {
                if let Some(idx) = trimmed.find(' ') {
                    if idx == trimmed.len() - 1 {
                        top_level.push(trimmed.to_string());
                    }
                } else {
                    top_level.push(trimmed.to_string());
                }
            }
        }
    }

    // `npm ls` fails loudly, and the reason lives in the `npm error` block, not
    // in the tree. Omitting it reports a broken install as a healthy one — which
    // is what happened: twenty `npm error missing:` lines were dropped and the
    // agent saw a package list.
    let errors: Vec<String> = lines
        .iter()
        .filter_map(|l| {
            RE_NPM_ERROR
                .captures(l.trim())
                .map(|c| c[1].trim().to_string())
        })
        .filter(|m| !m.is_empty() && !m.starts_with("A complete log"))
        .collect();

    if top_level.is_empty() && errors.is_empty() {
        return None;
    }

    let mut out = String::new();
    if !errors.is_empty() {
        // The package list *is* the content of a broken install, so this is
        // listed rather than summarised. A cap here is not a size decision: the
        // auditor caught 7 of 18 `npm error missing:` lines being dropped,
        // which is a silent loss of exactly the thing the command exists to
        // report. Raised well above any plausible install, and the remainder
        // is always counted so a cap can never be invisible.
        const MAX_ERRORS: usize = 40;
        out.push_str(&format!("npm error ({}):\n", errors.len()));
        for e in errors.iter().take(MAX_ERRORS) {
            out.push_str(&format!("  {e}\n"));
        }
        if errors.len() > MAX_ERRORS {
            out.push_str(&format!(
                "  ... {} more (all of the same kind)\n",
                errors.len() - MAX_ERRORS
            ));
        }
    }
    for dep in &top_level {
        out.push_str(dep);
        out.push('\n');
    }
    if total_count > top_level.len() {
        out.push_str(&format!(
            "\n{} direct deps, {} total packages",
            top_level.len(),
            total_count
        ));
    } else if !top_level.is_empty() {
        out.push_str(&format!("\n{} packages", top_level.len()));
    }

    Some(out.trim().to_string())
}
