use regex::Regex;
use std::collections::HashMap;

fn looks_like_rubocop_output(output: &str) -> bool {
    output.contains("offense") || output.contains("inspected") || output.contains(": C:")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Some("no offenses".to_string());
    }
    if !looks_like_rubocop_output(trimmed) {
        return None;
    }

    let re_rubocop_offense = Regex::new(r"^(.+?):(\d+):\d+:\s*[CWEF]:\s*(.+?):\s*(.+)").ok()?;
    let re_rubocop_summary = Regex::new(r"(\d+)\s+files?\s+inspected,\s*(\d+)\s+offenses?").ok()?;
    let re_rubocop_auto = Regex::new(r"(\d+)\s+offenses?\s+autocorrectable").ok()?;
    let re_rubocop_caret = Regex::new(r"^\s*\^+\s*$").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    #[derive(Clone)]
    struct Offense {
        file: String,
        line: String,
        cop: String,
        msg: String,
    }

    let mut offenses = Vec::new();
    let mut summary_line = String::new();
    let mut auto_line = String::new();

    for line in &lines {
        let trimmed = line.trim();

        if re_rubocop_caret.is_match(trimmed) {
            continue;
        }
        if re_rubocop_summary.is_match(trimmed) {
            summary_line = trimmed.to_string();
            continue;
        }
        if re_rubocop_auto.is_match(trimmed) {
            auto_line = trimmed.to_string();
            continue;
        }

        if let Some(caps) = re_rubocop_offense.captures(trimmed) {
            offenses.push(Offense {
                file: caps[1].to_string(),
                line: caps[2].to_string(),
                cop: caps[3].to_string(),
                msg: caps[4].to_string(),
            });
        }
    }

    if offenses.is_empty() {
        if !summary_line.is_empty() {
            return Some(summary_line);
        }
        return None;
    }

    // Group by cop
    let mut cop_map: HashMap<String, Vec<String>> = HashMap::new();
    for o in &offenses {
        let loc = format!("{}:{}", o.file, o.line);
        cop_map.entry(o.cop.clone()).or_insert_with(Vec::new).push(loc);
    }

    let mut cops: Vec<String> = cop_map.keys().cloned().collect();
    cops.sort();

    let mut out = Vec::new();
    for cop in &cops {
        let locs = &cop_map[cop];
        out.push(format!("{} ({}): {}", cop, locs.len(), locs.join(", ")));
    }

    out.push(String::new());
    if !summary_line.is_empty() {
        let line = if !auto_line.is_empty() {
            format!("{} ({})", summary_line, auto_line)
        } else {
            summary_line.clone()
        };
        out.push(line);
    } else {
        out.push(format!("{} offenses", offenses.len()));
    }

    Some(out.join("\n"))
}
