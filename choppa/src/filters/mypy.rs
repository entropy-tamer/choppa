use regex::Regex;
use std::collections::HashMap;

fn looks_like_mypy_output(output: &str) -> bool {
    output.contains("error:") || output.contains("Success:") || output.contains("Found")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_mypy_output(trimmed) {
        return None;
    }

    let re_mypy_error = Regex::new(r"^(.+?):(\d+):\s*(error|warning|note):\s*(.+?)(?:\s+\[(.+?)\])?\s*$").ok()?;
    let re_mypy_summary = Regex::new(r"(?i)^Found\s+\d+\s+errors?\s+in").ok()?;
    let re_mypy_success = Regex::new(r"(?i)^Success:").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct MypyError {
        file: String,
        line: String,
        code: String,
        msg: String,
    }

    let mut errors = Vec::new();
    let mut summary_line = String::new();

    for line in &lines {
        let trimmed = line.trim();

        if re_mypy_summary.is_match(trimmed) || re_mypy_success.is_match(trimmed) {
            summary_line = trimmed.to_string();
            continue;
        }

        if let Some(caps) = re_mypy_error.captures(trimmed) {
            let level = &caps[3];
            if level == "note" {
                continue;
            }
            let code = if !caps[5].is_empty() {
                caps[5].to_string()
            } else {
                "other".to_string()
            };
            errors.push(MypyError {
                file: caps[1].to_string(),
                line: caps[2].to_string(),
                code,
                msg: caps[4].to_string(),
            });
        }
    }

    if errors.is_empty() && !summary_line.is_empty() {
        return Some(summary_line);
    }
    if errors.is_empty() {
        return None;
    }

    // Group by code
    let mut code_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut code_msg: HashMap<String, String> = HashMap::new();
    for e in &errors {
        let loc = format!("{}:{}", e.file, e.line);
        code_map.entry(e.code.clone()).or_insert_with(Vec::new).push(loc);
        if !code_msg.contains_key(&e.code) {
            code_msg.insert(e.code.clone(), e.msg.clone());
        }
    }

    let mut codes: Vec<String> = code_map.keys().cloned().collect();
    codes.sort();

    let mut out = Vec::new();
    for code in &codes {
        let locs = &code_map[code];
        out.push(format!("[{}] ({}): {}", code, locs.len(), code_msg[code]));
        out.push(format!("  {}", locs.join(", ")));
    }

    if !summary_line.is_empty() {
        out.push(String::new());
        out.push(summary_line);
    } else {
        out.push(String::new());
        out.push(format!("{} errors", errors.len()));
    }

    Some(out.join("\n"))
}
