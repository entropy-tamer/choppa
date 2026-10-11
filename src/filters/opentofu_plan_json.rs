use serde_json::Value;

fn looks_like_opentofu_json_plan(output: &str) -> bool {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Quick heuristic before parsing
    if !trimmed.starts_with('[') && !trimmed.starts_with('{') {
        return false;
    }
    // Try parse
    match serde_json::from_str::<Value>(trimmed) {
        Ok(v) => {
            if let Some(arr) = v.as_array() {
                if arr.is_empty() {
                    return false;
                }
                return arr[0]
                    .get("type")
                    .and_then(|t| t.as_str())
                    .map(|s| s == "planned_action")
                    .unwrap_or(false);
            }
            // Some versions output object with "format_version"
            if let Some(obj) = v.as_object() {
                return obj.contains_key("format_version");
            }
            false
        }
        Err(_) => false,
    }
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_opentofu_json_plan(trimmed) {
        return None;
    }

    let value: Value = serde_json::from_str(trimmed).ok()?;
    let actions = if let Some(arr) = value.as_array() {
        arr.clone()
    } else if let Some(obj) = value.as_object() {
        // Some formats wrap actions under "planned_values" or similar; try to find array
        obj.get("planned_actions")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_else(|| vec![value])
    } else {
        return None;
    };

    let mut summary_add = 0usize;
    let mut summary_change = 0usize;
    let mut summary_destroy = 0usize;
    let mut resources = Vec::new();

    for action in actions {
        let obj = match action.as_object() {
            Some(o) => o,
            None => continue,
        };
        let change_type = obj
            .get("change")
            .and_then(|c| c.get("actions"))
            .and_then(|a| a.as_array())
            .and_then(|arr| arr.get(0))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let resource_addr = obj
            .get("change")
            .and_then(|c| c.get("address"))
            .and_then(|v| v.as_str())
            .unwrap_or("(unknown)");

        let resource_type = obj
            .get("change")
            .and_then(|c| c.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("");

        match change_type {
            "create" => {
                summary_add += 1;
                resources.push(format!("+ {} ({}) [create]", resource_type, resource_addr));
            }
            "delete" => {
                summary_destroy += 1;
                resources.push(format!("- {} ({}) [delete]", resource_type, resource_addr));
            }
            "update" => {
                summary_change += 1;
                resources.push(format!("~ {} ({}) [update]", resource_type, resource_addr));
            }
            "replace" | "delete_then_create" => {
                summary_change += 1;
                resources.push(format!("~ {} ({}) [replace]", resource_type, resource_addr));
            }
            _ => {}
        }
    }

    let mut out = Vec::new();
    out.push(format!(
        "Plan: {} to add, {} to change, {} to destroy",
        summary_add, summary_change, summary_destroy
    ));
    out.push(String::new());
    out.extend(resources);
    if out.len() <= 2 {
        // No resources detected
        return Some("no changes".to_string());
    }
    Some(out.join("\n"))
}
