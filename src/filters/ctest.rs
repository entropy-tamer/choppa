use regex::Regex;

fn looks_like_ctest_output(output: &str) -> bool {
    output.contains("Test #") || output.contains("tests passed") || output.contains("tests failed") || output.contains("FAILED")
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_ctest_output(trimmed) {
        return None;
    }

    // CTest summary patterns
    let re_summary = Regex::new(r"(\d+)/(\d+) Test #(\d+):\s*(.+?)\s+(Passed|Failed|Timeout|Not Run)").ok()?;
    let re_total = Regex::new(r"(\d+)% tests passed, (\d+) tests failed out of (\d+)").ok()?;
    let re_time = Regex::new(r"Total Test time.*?=(\s*[\d.]+)").ok()?;

    let mut passed = 0;
    let mut failed = 0;
    let mut failed_tests = Vec::new();
    let mut total_tests = 0;
    let mut total_time = String::new();

    for line in output.lines() {
        let trimmed = line.trim();

        if let Some(caps) = re_summary.captures(trimmed) {
            total_tests += 1;
            let test_name = caps.get(4).map(|m| m.as_str()).unwrap_or("");
            let status = caps.get(5).map(|m| m.as_str()).unwrap_or("");
            match status {
                "Passed" => passed += 1,
                "Failed" | "Timeout" => {
                    failed += 1;
                    failed_tests.push(format!("Test #{}: {} ({})", caps.get(3).map(|m| m.as_str()).unwrap_or("?"), test_name, status));
                }
                _ => {}
            }
        } else if let Some(caps) = re_total.captures(trimmed) {
            // Summary line at end
            passed = caps.get(1).map(|m| m.as_str()).unwrap_or("0").parse().unwrap_or(0);
            failed = caps.get(2).map(|m| m.as_str()).unwrap_or("0").parse().unwrap_or(0);
            total_tests = caps.get(3).map(|m| m.as_str()).unwrap_or("0").parse().unwrap_or(0);
        } else if let Some(caps) = re_time.captures(trimmed) {
            total_time = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string();
        }
    }

    if total_tests == 0 && failed_tests.is_empty() {
        return None;
    }

    let mut out = String::new();
    if !total_time.is_empty() {
        out.push_str(&format!("ctest: {} passed, {} failed / {} total ({}s)\n", passed, failed, total_tests, total_time));
    } else {
        out.push_str(&format!("ctest: {} passed, {} failed / {} total\n", passed, failed, total_tests));
    }

    if !failed_tests.is_empty() {
        out.push_str("  Failed:\n");
        for f in failed_tests.iter().take(10) {
            out.push_str(&format!("    {f}\n"));
        }
        if failed_tests.len() > 10 {
            out.push_str(&format!("    ... {} more failed\n", failed_tests.len() - 10));
        }
    }

    Some(out)
}