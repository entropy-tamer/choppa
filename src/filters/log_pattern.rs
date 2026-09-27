use regex::Regex;
use std::sync::LazyLock;

static PATTERN_REGEXES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    vec![
        Regex::new(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
            .expect("operation should succeed"),
        Regex::new(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}(:\d+)?\b")
            .expect("operation should succeed"),
        Regex::new(r"\b\d+(\.\d+)?(ms|ns|us|µs|s|m|h)\b").expect("operation should succeed"),
        Regex::new(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?(Z|[+-]\d{2}:?\d{2})?")
            .expect("operation should succeed"),
        Regex::new(r"\b\d{4}[-/]\d{2}[-/]\d{2}\b").expect("operation should succeed"),
        Regex::new(r"\b[0-9a-fA-F]{8,}\b").expect("operation should succeed"),
        Regex::new(r"(\w+=)\S+").expect("operation should succeed"),
        Regex::new(r#"['"][^'"]*['"]"#).expect("operation should succeed"),
        Regex::new(r"\b\d+(\.\d+)?\b").expect("operation should succeed"),
    ]
});

const PLACEHOLDER: &str = "<*>";

#[must_use]
pub fn compress_log_patterns(lines: &[&str]) -> Option<String> {
    if lines.len() < 10 {
        return None;
    }

    let mut groups: std::collections::HashMap<String, Vec<&str>> = std::collections::HashMap::new();

    for line in lines {
        let fingerprint = pattern_fingerprint(line);
        groups.entry(fingerprint).or_default().push(line);
    }

    if groups.len() == lines.len() {
        // No grouping benefit
        return None;
    }

    let mut result: Vec<String> = Vec::new();
    for (fingerprint, group_lines) in groups {
        if group_lines.len() > 2 {
            result.push(format!("{} (x{})", fingerprint, group_lines.len()));
        } else {
            for line in group_lines.iter().take(1) {
                result.push(line.to_string());
            }
        }
    }

    Some(result.join("\n"))
}

fn pattern_fingerprint(line: &str) -> String {
    let mut result = line.to_string();
    for re in PATTERN_REGEXES.iter() {
        result = re.replace_all(&result, PLACEHOLDER).to_string();
    }
    result
}
