fn looks_like_git_diff_output(output: &str) -> bool {
    output.contains("diff --git") || output.contains("---") || output.contains("+++")
}

fn filter_git_stat(output: &str) -> Option<String> {
    use regex::Regex;
    use std::sync::LazyLock;

    /// Compiled once. `Regex::new` costs tens of microseconds; building these
    /// per call put a full automaton build inside every invocation, and for a
    /// filter reached from `auto_detect` that is every unrecognised command.
    static RE_GIT_STAT_LINE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\s+(.+?)\s*\|\s+(\d+)\s*[+\-Bb]*")
            .expect("literal pattern for re_git_stat_line")
    });

    /// Compiled once. `Regex::new` costs tens of microseconds; building these
    /// per call put a full automaton build inside every invocation, and for a
    /// filter reached from `auto_detect` that is every unrecognised command.
    static RE_GIT_STAT_SUMMARY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(\d+) files? changed(?:, (\d+) insertions?\(\+\))?(?:, (\d+) deletions?\(-\))?",
        )
        .expect("literal pattern for re_git_stat_summary")
    });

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

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_git_diff_output(trimmed) {
        return filter_git_stat(trimmed);
    }

    // No "diff --git" headers — likely --stat or --numstat output
    if !trimmed.contains("diff --git") {
        return filter_git_stat(trimmed);
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    // Short diff: pass through as-is
    if lines.len() < 10 {
        return None;
    }

    #[derive(Clone)]
    struct FileStat {
        name: String,
        added: i32,
        removed: i32,
    }

    let mut stats = Vec::new();
    let mut current: Option<FileStat> = None;

    for line in &lines {
        if line.starts_with("diff --git") {
            if let Some(curr) = current.take() {
                stats.push(curr);
            }
            // Extract filename from "diff --git a/foo b/foo"
            let name = if let Some(idx) = line.find(" b/") {
                line[idx + 3..].to_string()
            } else {
                line.to_string()
            };
            current = Some(FileStat {
                name,
                added: 0,
                removed: 0,
            });
            continue;
        }
        if current.is_none() {
            continue;
        }
        let curr = current.as_mut().expect("operation should succeed");
        if line.starts_with('+') && !line.starts_with("+++") {
            curr.added += 1;
        } else if line.starts_with('-') && !line.starts_with("---") {
            curr.removed += 1;
        }
    }
    if let Some(curr) = current {
        stats.push(curr);
    }

    if stats.is_empty() {
        return filter_git_stat(trimmed);
    }

    let mut result = String::new();
    let mut total_added = 0;
    let mut total_removed = 0;

    for s in &stats {
        result.push_str(&format!("{}: +{} -{}\n", s.name, s.added, s.removed));
        total_added += s.added;
        total_removed += s.removed;
    }
    result.push_str(&format!(
        "{} files changed, +{} -{}",
        stats.len(),
        total_added,
        total_removed
    ));

    Some(result)
}
