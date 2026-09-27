#[derive(PartialEq)]
enum GitSection {
    Staged,
    Unstaged,
    Untracked,
}

fn looks_like_git_status_output(output: &str) -> bool {
    output.contains("Changes to be committed")
        || output.contains("Changes not staged for commit")
        || output.contains("Untracked files")
        || output.contains("On branch")
        || output.contains("modified:")
}

fn parse_status_file(line: &str) -> Option<String> {
    let prefixes = [
        "new file:",
        "modified:",
        "deleted:",
        "renamed:",
        "copied:",
        "typechange:",
    ];

    for prefix in &prefixes {
        if line.starts_with(prefix) {
            let name = line.trim_start_matches(prefix).trim();
            return Some(if *prefix == "deleted:" {
                format!("{name} (deleted)")
            } else if *prefix == "new file:" {
                format!("{name} (new)")
            } else {
                name.to_string()
            });
        }
    }
    None
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_git_status_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    let mut staged = Vec::new();
    let mut unstaged = Vec::new();
    let mut untracked = Vec::new();
    let mut section = None;

    for line in &lines {
        let trimmed_line = line.trim();

        // Detect section headers
        if trimmed_line.starts_with("Changes to be committed") {
            section = Some(GitSection::Staged);
            continue;
        }
        if trimmed_line.starts_with("Changes not staged for commit") {
            section = Some(GitSection::Unstaged);
            continue;
        }
        if trimmed_line.starts_with("Untracked files") {
            section = Some(GitSection::Untracked);
            continue;
        }

        // Skip hint lines and empty lines
        if trimmed_line.starts_with("(use ")
            || trimmed_line.is_empty()
            || trimmed_line.starts_with("On branch")
            || trimmed_line.starts_with("Your branch")
            || trimmed_line.starts_with("no changes added")
            || trimmed_line.starts_with("nothing to commit")
        {
            continue;
        }

        match section {
            Some(GitSection::Staged) => {
                if let Some(f) = parse_status_file(trimmed_line) {
                    staged.push(f);
                }
            }
            Some(GitSection::Unstaged) => {
                if let Some(f) = parse_status_file(trimmed_line) {
                    unstaged.push(f);
                }
            }
            Some(GitSection::Untracked) if line.starts_with('\t') || line.starts_with("  ") => {
                untracked.push(trimmed_line.to_string());
            }
            Some(GitSection::Untracked) => {}
            None => {}
        }
    }

    // Detect clean working tree
    if staged.is_empty() && unstaged.is_empty() && untracked.is_empty() {
        if output.contains("nothing to commit") {
            return Some("clean".to_string());
        }
        return None;
    }

    let mut result = String::new();

    if !staged.is_empty() {
        result.push_str(&format!(
            "staged({}): {}\n",
            staged.len(),
            staged.join(", ")
        ));
    }
    if !unstaged.is_empty() {
        result.push_str(&format!(
            "unstaged({}): {}\n",
            unstaged.len(),
            unstaged.join(", ")
        ));
    }
    if !untracked.is_empty() {
        result.push_str(&format!(
            "untracked({}): {}\n",
            untracked.len(),
            untracked.join(", ")
        ));
    }

    Some(result.trim().to_string())
}
