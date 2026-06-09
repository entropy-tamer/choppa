fn looks_like_docker_diff_output(output: &str) -> bool {
    output.lines().any(|line| {
        let line = line.trim();
        line.starts_with('A') || line.starts_with('C') || line.starts_with('D')
    })
}

#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_docker_diff_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();

    let mut added = 0;
    let mut changed = 0;
    let mut deleted = 0;
    let mut added_paths = Vec::new();
    let mut changed_paths = Vec::new();
    let mut deleted_paths = Vec::new();

    for line in &lines {
        let line = line.trim();
        if line.is_empty() || line.len() < 3 {
            continue;
        }

        match line.chars().next() {
            Some('A') => {
                added += 1;
                if added <= 10 {
                    added_paths.push(line[1..].trim().to_string());
                }
            }
            Some('C') => {
                changed += 1;
                if changed <= 10 {
                    changed_paths.push(line[1..].trim().to_string());
                }
            }
            Some('D') => {
                deleted += 1;
                if deleted <= 10 {
                    deleted_paths.push(line[1..].trim().to_string());
                }
            }
            _ => {}
        }
    }

    let total = added + changed + deleted;
    if total == 0 {
        return None;
    }

    let mut out = Vec::new();

    if total <= 10 {
        // Show all paths when few changes
        for p in &added_paths {
            out.push(format!("A {p}"));
        }
        for p in &changed_paths {
            out.push(format!("C {p}"));
        }
        for p in &deleted_paths {
            out.push(format!("D {p}"));
        }
    } else {
        // Summary only
        let mut parts = Vec::new();
        if added > 0 {
            parts.push(format!("added({added})"));
        }
        if changed > 0 {
            parts.push(format!("changed({changed})"));
        }
        if deleted > 0 {
            parts.push(format!("deleted({deleted})"));
        }
        out.push(parts.join(" "));
    }

    Some(out.join("\n"))
}
