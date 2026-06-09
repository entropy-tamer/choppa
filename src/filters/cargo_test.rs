use regex::Regex;

fn looks_like_cargo_test_output(output: &str) -> bool {
    output.contains("test result:") || output.contains("running") || output.contains("test ")
}

#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_cargo_test_output(trimmed) {
        return None;
    }

    let re_cargo_test_result = Regex::new(r"(?m)^test result:\s*(ok|FAILED)\.\s*(\d+)\s*passed;\s*(\d+)\s*failed;\s*(\d+)\s*ignored;").ok()?;
    let re_cargo_test_line = Regex::new(r"(?m)^test\s+(\S+)\s+\.\.\.\s+(ok|FAILED|ignored)").ok()?;
    let re_cargo_test_running = Regex::new(r"(?m)^running \d+ tests?$").ok()?;
    let re_cargo_doc_test = Regex::new(r"(?m)^Doc-tests\s+").ok()?;
    let re_cargo_test_noise = Regex::new(r"(?i)^\s*(Compiling|Downloading|Finished|Executable|warning:)\s+").ok()?;
    let re_cargo_failure_header = Regex::new(r"^-+\s+(.+?)\s+stdout\s+-+$").ok()?;
    let re_cargo_failures_marker = Regex::new(r"(?m)^failures:$").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut total_passed = 0;
    let mut total_failed = 0;
    let mut total_ignored = 0;
    let mut result_count = 0;
    let mut failures = Vec::new();
    let mut in_fail_block = false;
    let mut in_doc_tests = false;
    let mut doc_failed = false;

    for line in &lines {
        let trimmed = line.trim();

        if trimmed.is_empty() {
            if in_fail_block {
                failures.push(String::new());
            }
            continue;
        }

        // Skip compilation noise
        if re_cargo_test_noise.is_match(trimmed) {
            continue;
        }

        // Skip "running N tests"
        if re_cargo_test_running.is_match(trimmed) {
            continue;
        }

        // Doc-tests section
        if re_cargo_doc_test.is_match(trimmed) {
            in_doc_tests = true;
            in_fail_block = false;
            continue;
        }

        // Test result summary line
        if let Some(caps) = re_cargo_test_result.captures(trimmed) {
            let p = caps[2].parse::<i32>().unwrap_or(0);
            let f = caps[3].parse::<i32>().unwrap_or(0);
            let ig = caps[4].parse::<i32>().unwrap_or(0);
            total_passed += p;
            total_failed += f;
            total_ignored += ig;
            result_count += 1;
            if in_doc_tests && f > 0 {
                doc_failed = true;
            }
            in_fail_block = false;
            in_doc_tests = false;
            continue;
        }

        // Failure block header
        if re_cargo_failure_header.is_match(trimmed) {
            in_fail_block = true;
            failures.push(trimmed.to_string());
            continue;
        }

        // "failures:" marker
        if re_cargo_failures_marker.is_match(trimmed) {
            in_fail_block = false;
            continue;
        }

        // Individual test line: skip passing, capture failed
        if let Some(caps) = re_cargo_test_line.captures(trimmed) {
            if caps[2] == *"FAILED" {
                in_fail_block = false;
            }
            continue;
        }

        // Collect failure context
        if in_fail_block {
            failures.push(line.to_string());
            continue;
        }
    }

    // Fallback if no results found
    if result_count == 0 {
        return None;
    }

    let total_all = total_passed + total_failed + total_ignored;

    // All passed
    if total_failed == 0 && total_all > 0 {
        return Some(format!("all {total_all} tests passed"));
    }

    // Build failure output
    let mut out = String::new();

    if !failures.is_empty() {
        for f in &failures {
            out.push_str(f);
            out.push('\n');
        }
        out.push('\n');
    }

    let mut parts = Vec::new();
    if total_passed > 0 {
        parts.push(format!("{total_passed} passed"));
    }
    if total_failed > 0 {
        parts.push(format!("{total_failed} failed"));
    }
    if total_ignored > 0 {
        parts.push(format!("{total_ignored} ignored"));
    }
    out.push_str(&parts.join(", "));

    if doc_failed {
        out.push_str(" (includes doc-test failures)");
    }

    Some(out.trim().to_string())
}
