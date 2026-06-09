#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Parse JSON
    let parsed: serde_json::Value = serde_json::from_str(trimmed).ok()?;

    // Always redact sensitive data
    let redacted = crate::filters::redact::redact_json(&parsed);

    // If large enough, summarize structure. If small, preserve redacted values.
    if trimmed.len() < 500 && is_small_json(&redacted) {
        let result = serde_json::to_string_pretty(&redacted).ok()?;
        return Some(result);
    }

    // Always deep-compress large docker inspect output
    let result = crate::filters::json_compress::compress_json(redacted);
    Some(result)
}

fn is_small_json(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Array(arr) => arr.len() <= 5,
        serde_json::Value::Object(obj) => obj.len() <= 5,
        _ => true,
    }
}
