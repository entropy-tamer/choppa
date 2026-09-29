use regex::Regex;

fn looks_like_terraform_plan_output(output: &str) -> bool {
    output.contains("Plan:") || output.contains("will be") || output.contains("No changes")
}

fn map_tf_action(desc: &str) -> String {
    let lower = desc.to_lowercase();
    if lower.contains("destroy") {
        "destroy".to_string()
    } else if lower.contains("creat") {
        "create".to_string()
    } else if lower.contains("update") {
        "update".to_string()
    } else if lower.contains("replace") {
        "replace".to_string()
    } else if lower.contains("read") {
        "read".to_string()
    } else {
        desc.trim().trim_end_matches('.').to_string()
    }
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_terraform_plan_output(trimmed) {
        return None;
    }

    let re_tf_plan_summary =
        Regex::new(r"Plan:\s+(\d+)\s+to add,\s+(\d+)\s+to change,\s+(\d+)\s+to destroy").ok()?;
    let re_tf_resource_action = Regex::new(r"^#\s+(\S+)\s+will be\s+(.+)$").ok()?;
    let re_tf_resource_must_replace = Regex::new(r"^#\s+(\S+)\s+must be\s+(.+)$").ok()?;
    let re_tf_changed_attr = Regex::new(r"^\s+~\s+(.+)").ok()?;
    let re_tf_no_changes = Regex::new(r"(?i)no changes").ok()?;
    let re_tf_plan_error = Regex::new(r"(?i)^(error|warning)\b").ok()?;
    let re_tf_error_colon = Regex::new(r"(?i)error:").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    // Check for no changes
    for line in &lines {
        let trimmed = line.trim();
        if re_tf_no_changes.is_match(trimmed) && !re_tf_plan_error.is_match(trimmed) {
            return Some("no changes".to_string());
        }
    }

    let mut resources = Vec::new();
    let mut changed_attrs = Vec::new();
    let mut current_res = String::new();
    let mut summary = String::new();
    let mut errors = Vec::new();
    let mut in_resource = false;

    for line in &lines {
        let trimmed = line.trim();

        // Capture summary
        if let Some(caps) = re_tf_plan_summary.captures(trimmed) {
            summary = format!(
                "Plan: {} to add, {} to change, {} to destroy",
                &caps[1], &caps[2], &caps[3]
            );
            continue;
        }

        // Capture resource action
        if let Some(caps) = re_tf_resource_action.captures(trimmed) {
            // Flush previous resource
            if !current_res.is_empty() {
                let entry = if changed_attrs.is_empty() {
                    current_res.clone()
                } else {
                    format!("{}\n{}", current_res, changed_attrs.join("\n"))
                };
                resources.push(entry);
                changed_attrs.clear();
            }
            let action = map_tf_action(&caps[2]);
            current_res = format!("~ {} ({})", &caps[1], action);
            in_resource = true;
            continue;
        }

        if let Some(caps) = re_tf_resource_must_replace.captures(trimmed) {
            // Flush previous resource
            if !current_res.is_empty() {
                let entry = if changed_attrs.is_empty() {
                    current_res.clone()
                } else {
                    format!("{}\n{}", current_res, changed_attrs.join("\n"))
                };
                resources.push(entry);
                changed_attrs.clear();
            }
            current_res = format!("~ {} (replace)", &caps[1]);
            in_resource = true;
            continue;
        }

        // Capture changed attributes within resource block
        if in_resource {
            if let Some(caps) = re_tf_changed_attr.captures(line) {
                changed_attrs.push(format!("    ~ {}", caps[1].trim()));
                continue;
            }
        }

        // Capture errors/warnings
        if re_tf_plan_error.is_match(trimmed) || re_tf_error_colon.is_match(trimmed) {
            errors.push(trimmed.to_string());
        }
    }

    // Flush last resource
    if !current_res.is_empty() {
        let entry = if changed_attrs.is_empty() {
            current_res
        } else {
            format!("{}\n{}", current_res, changed_attrs.join("\n"))
        };
        resources.push(entry);
    }

    let mut out = Vec::new();

    if !summary.is_empty() {
        out.push(summary);
        out.push(String::new());
    }

    for r in &resources {
        out.push(r.clone());
    }

    if !errors.is_empty() {
        out.push(String::new());
        for e in &errors {
            out.push(e.clone());
        }
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
