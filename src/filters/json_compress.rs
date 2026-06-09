use serde_json::Value;

#[must_use]
pub fn compress_json(value: Value) -> String {
    compress_json_value(value, 0)
}

fn compress_json_value(value: Value, depth: usize) -> String {
    const MAX_DEPTH: usize = 2;

    match value {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => {
            if n.is_i64() {
                n.as_i64().expect("operation should succeed").to_string()
            } else if let Some(f) = n.as_f64() {
                if f.fract() == 0.0 {
                    format!("{f:.0}")
                } else {
                    format!("{f:.2}")
                }
            } else {
                n.to_string()
            }
        }
        Value::String(s) => {
            if s.len() > 50 {
                format!("\"{}...\"", &s[..50])
            } else {
                format!("\"{s}\"")
            }
        }
        Value::Array(arr) => {
            if depth >= MAX_DEPTH {
                format!("[Array of {} items]", arr.len())
            } else if arr.is_empty() {
                "[]".to_string()
            } else if arr.len() == 1 {
                format!("[{}]", compress_json_value(arr[0].clone(), depth + 1))
            } else {
                format!(
                    "[{} x{}]",
                    compress_json_value(arr[0].clone(), depth + 1),
                    arr.len()
                )
            }
        }
        Value::Object(obj) => {
            if depth >= MAX_DEPTH {
                format!("{{Object with {} keys}}", obj.len())
            } else if obj.is_empty() {
                "{}".to_string()
            } else {
                let keys: Vec<String> = obj.keys().take(5).cloned().collect();
                if keys.len() < obj.len() {
                    format!("{{{{{}...}}}} ({} keys)", keys.join(", "), obj.len())
                } else {
                    format!("{{{}}}", keys.join(", "))
                }
            }
        }
    }
}
