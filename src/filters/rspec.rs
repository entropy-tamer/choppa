use regex::Regex;

fn looks_like_rspec_output(output: &str) -> bool {
    output.contains("examples") || output.contains("Finished in") || output.contains("Failed examples")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_rspec_output(trimmed) {
        return None;
    }

    let re_rspec_summary = Regex::new(r"(\d+)\s+examples?,\s*(\d+)\s+failures?").ok()?;
    let re_rspec_finished = Regex::new(r"(?i)^Finished in\s+([\d.]+)\s+seconds?").ok()?;
    let re_rspec_failed_line = Regex::new(r"^rspec\s+(.+)").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut summary_line = String::new();
    let mut time_line = String::new();
    let mut failed_examples = Vec::new();
    let mut in_failed_examples = false;

    for line in &lines {
        let trimmed = line.trim();

        if trimmed == "Failed examples:" {
            in_failed_examples = true;
            continue;
        }

        if in_failed_examples {
            if let Some(caps) = re_rspec_failed_line.captures(trimmed) {
                failed_examples.push(trimmed.to_string());
            }
        }

        if re_rspec_summary.is_match(trimmed) {
            summary_line = trimmed.to_string();
        }
        if let Some(caps) = re_rspec_finished.captures(trimmed) {
            time_line = format!("{}s", caps[1].to_string());
        }
    }

    if summary_line.is_empty() {
        return None;
    }

    let mut out = Vec::new();
    for f in &failed_examples {
        out.push(f.clone());
    }
    if !out.is_empty() {
        out.push(String::new());
    }

    let summary = if !time_line.is_empty() {
        format!("{} ({})", summary_line, time_line)
    } else {
        summary_line.clone()
    };
    out.push(summary);

    Some(out.join("\n"))
}
