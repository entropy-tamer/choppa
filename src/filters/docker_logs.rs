#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    
    // Check if JSON logs (lines start with {)
    let is_json_logs = lines.iter().any(|line| line.trim().starts_with('{'));
    
    if is_json_logs {
        // Delegate to json_compress for JSON logs
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            Some(crate::filters::json_compress::compress_json(value))
        } else {
            None
        }
    } else {
        // For text logs, just return as-is for now
        // Could add text log compression later
        None
    }
}
