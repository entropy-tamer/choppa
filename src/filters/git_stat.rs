use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_GIT_STAT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s+(.+?)\s*\|\s+(\d+)\s*[+\-Bb]*").expect("literal pattern for re_git_stat_line")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_GIT_STAT_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+) files? changed(?:, (\d+) insertions?\(\+\))?(?:, (\d+) deletions?\(-\))?")
        .expect("literal pattern for re_git_stat_summary")
});

fn looks_like_git_stat_output(s: &str) -> bool {
    let re = Regex::new(r"^\s+(.+?)\s*\|\s+(\d+)\s*[+\-Bb]*");
    let re = match re {
        Ok(r) => r,
        Err(_) => return false,
    };
    let lines: Vec<&str> = s.lines().take(10).collect();
    for line in lines {
        if re.is_match(line) {
            return true;
        }
    }
    false
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    if !looks_like_git_stat_output(output) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct FileStat {
        name: String,
        changes: i32,
    }

    let mut files = Vec::new();
    let mut summary_line = String::new();

    for line in &lines {
        if let Some(caps) = RE_GIT_STAT_LINE.captures(line) {
            let name = caps[1].trim().to_string();
            let changes = caps[2].parse::<i32>().unwrap_or(0);
            files.push(FileStat { name, changes });
            continue;
        }
        if RE_GIT_STAT_SUMMARY.is_match(line) {
            summary_line = line.trim().to_string();
        }
    }

    // Not enough files to bother compressing
    if files.len() <= 5 || summary_line.is_empty() {
        return None;
    }

    files.sort_by_key(|b| std::cmp::Reverse(b.changes));

    const TOP_N: usize = 5;
    let limit = TOP_N.min(files.len());

    let top_parts: Vec<String> = files
        .iter()
        .take(limit)
        .map(|f| format!("{} ({})", f.name, f.changes))
        .collect();

    Some(format!("{}\ntop: {}", summary_line, top_parts.join(", ")))
}
