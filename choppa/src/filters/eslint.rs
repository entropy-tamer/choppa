use regex::Regex;
use std::collections::HashMap;

fn looks_like_eslint_output(output: &str) -> bool {
    output.contains("error") || output.contains("warning") || output.contains("problems")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Some("no problems".to_string());
    }
    if !looks_like_eslint_output(trimmed) {
        return None;
    }

    let re_eslint_problem = Regex::new(r"^\s*(\d+):(\d+)\s+(error|warning)\s+(.+?)\s{2,}(\S+)\s*$").ok()?;
    let re_eslint_file_header = Regex::new(r"^(\S.*\.\w+)\s*$").ok()?;
    let re_eslint_summary = Regex::new(r"(\d+)\s+problems?\s+\((\d+)\s+errors?,\s*(\d+)\s+warnings?\)").ok()?;
    let re_eslint_fixable = Regex::new(r"(\d+)\s+errors?\s+and\s+(\d+)\s+warnings?\s+potentially\s+fixable").ok()?;
    let re_eslint_source_line = Regex::new(r"^\s*\d+\s*\|").ok()?;
    let re_eslint_caret = Regex::new(r"^\s*\^+\s*$").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct EslintProblem {
        file: String,
        line: String,
        level: String,
        message: String,
        rule: String,
    }

    let mut problems = Vec::new();
    let mut current_file = String::new();
    let mut fixable_msg = String::new();
    let mut error_count = 0;
    let mut warn_count = 0;

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            continue;
        }

        // Skip source code snippets and carets
        if re_eslint_source_line.is_match(line) || re_eslint_caret.is_match(trimmed) {
            continue;
        }

        // Check for fixable message
        if let Some(caps) = re_eslint_fixable.captures(trimmed) {
            fixable_msg = trimmed.to_string();
            continue;
        }

        // Skip summary line
        if re_eslint_summary.is_match(trimmed) {
            continue;
        }

        // Problem line
        if let Some(caps) = re_eslint_problem.captures(line) {
            let p = EslintProblem {
                file: current_file.clone(),
                line: caps[1].to_string(),
                level: caps[3].to_string(),
                message: caps[4].to_string(),
                rule: caps[5].to_string(),
            };
            problems.push(p);
            if caps[3] == *"error" {
                error_count += 1;
            } else {
                warn_count += 1;
            }
            continue;
        }

        // File header
        if re_eslint_file_header.is_match(trimmed) {
            current_file = trimmed.to_string();
            continue;
        }
    }

    if problems.is_empty() {
        return Some("no problems".to_string());
    }

    // Group by rule
    let mut rule_map: HashMap<String, Vec<String>> = HashMap::new();
    let mut rule_level: HashMap<String, String> = HashMap::new();
    let mut rule_msg: HashMap<String, String> = HashMap::new();

    for p in &problems {
        let loc = format!("{}:{}", p.file, p.line);
        rule_map.entry(p.rule.clone()).or_insert_with(Vec::new).push(loc);
        if !rule_level.contains_key(&p.rule) {
            rule_level.insert(p.rule.clone(), p.level.clone());
            rule_msg.insert(p.rule.clone(), p.message.clone());
        }
    }

    let mut rules: Vec<String> = rule_map.keys().cloned().collect();
    rules.sort();

    let mut out = Vec::new();
    for rule in &rules {
        let locs = &rule_map[rule];
        out.push(format!("{} ({}): {}", rule, locs.len(), locs.join(", ")));
    }

    out.push(String::new());
    out.push(format!("{} problems ({} errors, {} warnings)", problems.len(), error_count, warn_count));

    if !fixable_msg.is_empty() {
        out.push(fixable_msg);
    }

    Some(out.join("\n"))
}
