use regex::Regex;

fn looks_like_npm_test_output(output: &str) -> bool {
    output.contains("Test Suites") || output.contains("Tests") || output.contains("passing") || output.contains("failing")
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_npm_test_output(trimmed) {
        return None;
    }

    let re_summary_line = Regex::new(r"(?i)(Tests?|Test Suites?):\s+.*(\d+)\s+(passed|failed|skipped)").ok()?;
    let re_tests_failed = Regex::new(r"(?i)(\d+) failed").ok()?;
    let re_tests_passed = Regex::new(r"(?i)(\d+) passed").ok()?;
    let re_tests_skipped = Regex::new(r"(?i)(\d+) skipped").ok()?;
    let re_tests_total = Regex::new(r"(?i)(\d+) total").ok()?;
    let re_fail_block = Regex::new(r"(?i)^\s*(FAIL|FAILED|x)\s+").ok()?;
    let re_fail_suite = Regex::new(r"(?i)^FAIL\s+(.+)").ok()?;
    let re_summary_section = Regex::new(r"(?i)^(Tests?|Test Suites?|Snapshots?|Time):").ok()?;
    let re_mocha_passing = Regex::new(r"(\d+) passing").ok()?;
    let re_mocha_failing = Regex::new(r"(\d+) failing").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut failures = Vec::new();
    let mut summary_lines = Vec::new();
    let mut in_failure = false;
    let mut total_passed = 0;
    let mut total_failed = 0;
    let mut total_skipped = 0;
    let mut found_summary = false;

    for line in &lines {
        let trimmed = line.trim();

        // Collect summary section lines
        if re_summary_section.is_match(trimmed) {
            summary_lines.push(trimmed.to_string());
            found_summary = true;

            if let Some(caps) = re_tests_failed.captures(trimmed) {
                total_failed = caps[1].parse().unwrap_or(0);
            }
            if let Some(caps) = re_tests_passed.captures(trimmed) {
                total_passed = caps[1].parse().unwrap_or(0);
            }
            if let Some(caps) = re_tests_skipped.captures(trimmed) {
                total_skipped = caps[1].parse().unwrap_or(0);
            }
            continue;
        }

        // Detect start of failure block
        if re_fail_block.is_match(trimmed) || re_fail_suite.is_match(trimmed) ||
           trimmed.contains("FAIL") && (trimmed.contains(".test.") || trimmed.contains(".spec.")) {
            in_failure = true;
            failures.push(line.to_string());
            continue;
        }

        // Detect error assertion lines
        if trimmed.contains("Expected:") || trimmed.contains("Received:") ||
           trimmed.contains("expect(") || trimmed.contains("AssertionError") ||
           trimmed.contains("Error:") || trimmed.contains("thrown:") {
            in_failure = true;
            failures.push(line.to_string());
            continue;
        }

        // Continue collecting failure context
        if in_failure {
            if trimmed.is_empty() {
                failures.push(String::new());
                in_failure = false;
                continue;
            }
            if trimmed.starts_with("PASS") || trimmed.starts_with("Test Suites:") {
                in_failure = false;
                if re_summary_section.is_match(trimmed) {
                    summary_lines.push(trimmed.to_string());
                    found_summary = true;
                }
                continue;
            }
            failures.push(line.to_string());
            continue;
        }
    }

    // If no summary found, try to count from raw output
    if !found_summary {
        for line in &lines {
            let trimmed = line.trim();
            if trimmed.contains("passing") {
                if let Some(caps) = re_mocha_passing.captures(trimmed) {
                    total_passed = caps[1].parse().unwrap_or(0);
                }
            }
            if trimmed.contains("failing") {
                if let Some(caps) = re_mocha_failing.captures(trimmed) {
                    total_failed = caps[1].parse().unwrap_or(0);
                }
            }
        }
    }

    // All passed - ultra compact
    let total = total_passed + total_failed + total_skipped;
    if total_failed == 0 && total > 0 {
        return Some(format!("all {} tests passed", total));
    }

    // Build output with failures + summary
    let mut out = String::new();

    if !failures.is_empty() {
        for f in &failures {
            out.push_str(f);
            out.push('\n');
        }
    }

    // Summary line
    let mut parts = Vec::new();
    if total_passed > 0 {
        parts.push(format!("{} passed", total_passed));
    }
    if total_failed > 0 {
        parts.push(format!("{} failed", total_failed));
    }
    if total_skipped > 0 {
        parts.push(format!("{} skipped", total_skipped));
    }
    if !parts.is_empty() {
        out.push_str(&format!("\n{}", parts.join(", ")));
    }

    let result = out.trim().to_string();
    if result.is_empty() {
        return None;
    }
    Some(result)
}
