fn is_az_error(output: &str) -> bool {
    output.contains("ERROR:")
        || output.contains("\"error\"")
        || output.contains("AuthorizationFailed")
        || output.contains("ResourceNotFound")
        || output.contains("InvalidAuthenticationToken")
}

#[must_use]
pub fn compress_generic(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_az_error(trimmed) {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        Some(crate::filters::json_compress::compress_json(value))
    } else {
        None
    }
}

fn extract_az_state(obj: &serde_json::Value) -> String {
    if let Some(ps) = obj.get("powerState").and_then(|v| v.as_str()) {
        if !ps.is_empty() {
            return ps.to_string();
        }
    }
    if let Some(ps) = obj.get("provisioningState").and_then(|v| v.as_str()) {
        if !ps.is_empty() {
            return ps.to_string();
        }
    }
    if let Some(iv) = obj.get("instanceView").and_then(|v| v.as_object()) {
        if let Some(statuses) = iv.get("statuses").and_then(|v| v.as_array()) {
            for s in statuses {
                if let Some(st) = s.as_object() {
                    if let Some(code) = st.get("code").and_then(|v| v.as_str()) {
                        if code.starts_with("PowerState/") {
                            return code.trim_start_matches("PowerState/").to_string();
                        }
                    }
                }
            }
        }
    }
    "(unknown)".to_string()
}

fn format_az_resources(items: &[serde_json::Value], label: &str) -> String {
    if items.is_empty() {
        return format!("No {} found", label.to_lowercase());
    }

    let mut lines = Vec::new();
    for item in items {
        if let Some(obj) = item.as_object() {
            let name = obj.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let rg = obj
                .get("resourceGroup")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let state = extract_az_state(item);
            lines.push(format!("{name}  {rg}  {state}"));
        }
    }

    if lines.is_empty() {
        return format!("No {} found", label.to_lowercase());
    }

    let header = format!("{} ({}):", label, lines.len());
    format!("{}\n{}", header, lines.join("\n"))
}

#[must_use]
pub fn compress_vm_list(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_az_error(trimmed) {
        return None;
    }

    if let Ok(vms) = serde_json::from_str::<serde_json::Value>(trimmed) {
        let items = if let Some(arr) = vms.as_array() {
            arr.clone()
        } else if let Some(data) = vms.as_object() {
            if let Some(value) = data.get("value").and_then(|v| v.as_array()) {
                value.clone()
            } else {
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    return Some(crate::filters::json_compress::compress_json(value));
                }
                return None;
            }
        } else {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                return Some(crate::filters::json_compress::compress_json(value));
            }
            return None;
        };
        return Some(format_az_resources(&items, "VMs"));
    }

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        Some(crate::filters::json_compress::compress_json(value))
    } else {
        None
    }
}

#[must_use]
pub fn compress_resource_list(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_az_error(trimmed) {
        return None;
    }

    if let Ok(resources) = serde_json::from_str::<serde_json::Value>(trimmed) {
        let items = if let Some(arr) = resources.as_array() {
            arr.clone()
        } else {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
                return Some(crate::filters::json_compress::compress_json(value));
            }
            return None;
        };
        return Some(format_az_resources(&items, "Resources"));
    }

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        Some(crate::filters::json_compress::compress_json(value))
    } else {
        None
    }
}
