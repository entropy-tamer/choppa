use regex::Regex;

fn looks_like_npm_list_output(output: &str) -> bool {
    output.contains('@') && output.lines().any(|line| line.contains("├─") || line.contains("└─"))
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

    let re_list_dep = Regex::new(r"^[a-z@].*@\d|^[+`|\\/ ]+[a-z@].*@\d").ok()?;
    let re_top_level_dep = Regex::new(r"^[+`|\\]+--\s+(.+@\S+)").ok()?;
    let re_direct_dep = Regex::new(r"^[+`]--\s+(.+@\S+)").ok()?;

    let mut top_level = Vec::new();
    let mut total_count = 0;

    for line in &lines {
        // Count all packages (any line with name@version pattern)
        if line.contains('@') && re_list_dep.is_match(line.trim()) {
            total_count += 1;
        }

        // Top-level deps are prefixed with +-- or `--
        if let Some(caps) = re_direct_dep.captures(line) {
            top_level.push(caps[1].to_string());
        }
    }

    if top_level.is_empty() {
        // Fallback: try to extract from simpler format (npm ls --depth=0)
        for line in &lines {
            let trimmed = line.trim();
            if let Some(caps) = re_top_level_dep.captures(line) {
                top_level.push(caps[1].to_string());
            } else if trimmed.contains('@') && !trimmed.starts_with(' ') && !trimmed.contains("──") {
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

    if top_level.is_empty() {
        return None;
    }

    let mut out = String::new();
    for dep in &top_level {
        out.push_str(dep);
        out.push('\n');
    }
    if total_count > top_level.len() {
        out.push_str(&format!("\n{} direct deps, {} total packages", top_level.len(), total_count));
    } else {
        out.push_str(&format!("\n{} packages", top_level.len()));
    }

    Some(out.trim().to_string())
}
