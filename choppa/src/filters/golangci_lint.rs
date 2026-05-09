use regex::Regex;

fn looks_like_golangci_lint_output(output: &str) -> bool {
    output.contains(".go:") || output.contains("issues")
}

fn strip_ansi(s: &str) -> String {
    // Simple ANSI escape code removal
    let mut result = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if let Some(&'[') = chars.peek() {
                chars.next();
                // Skip until 'm'
                while let Some(&next) = chars.peek() {
                    chars.next();
                    if next == 'm' {
                        break;
                    }
                }
            }
        } else {
            result.push(c);
        }
    }
    result
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = strip_ansi(output.trim());
    if trimmed.is_empty() {
        return Some("no issues".to_string());
    }
    if !looks_like_golangci_lint_output(&trimmed) {
        return None;
    }

    let re_golangci_issue = Regex::new(r"^(.+\.go:\d+(?::\d+)?): .+ \((\w+)\)\s*$").ok()?;
    let re_golangci_summary = Regex::new(r"^(\d+) issues?\.$").ok()?;

    let lines: Vec<&str> = trimmed.lines().collect();

    let mut linter_locs: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let mut linter_order: Vec<String> = Vec::new();

    for line in &lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(caps) = re_golangci_issue.captures(line) {
            let loc = caps[1].to_string();
            let linter = caps[2].to_string();
            if !linter_locs.contains_key(&linter) {
                linter_order.push(linter.clone());
            }
            linter_locs.entry(linter).or_insert_with(Vec::new).push(loc);
        }
    }

    if linter_locs.is_empty() {
        return Some("no issues".to_string());
    }

    // Sort linters alphabetically for deterministic output
    linter_order.sort();

    let mut out = Vec::new();
    let mut total_issues = 0;

    for linter in &linter_order {
        let locs = &linter_locs[linter];
        total_issues += locs.len();

        let samples = if locs.len() <= 2 {
            locs.clone()
        } else {
            locs[..2].to_vec()
        };

        let mut line = format!("{} ({}): {}", linter, locs.len(), samples.join(", "));
        if locs.len() > 2 {
            line.push_str(&format!(", +{} more", locs.len() - 2));
        }
        out.push(line);
    }

    out.push(String::new());
    out.push(format!("{} issue(s)", total_issues));

    Some(out.join("\n"))
}
