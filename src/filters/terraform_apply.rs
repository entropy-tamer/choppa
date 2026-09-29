use regex::Regex;

fn looks_like_terraform_apply_output(output: &str) -> bool {
    output.contains("Creating")
        || output.contains("Modifying")
        || output.contains("Destroying")
        || output.contains("Apply complete")
}

fn map_tf_apply_action(completion: &str) -> String {
    let lower = completion.to_lowercase();
    if lower.contains("creation") {
        "created".to_string()
    } else if lower.contains("modification") {
        "updated".to_string()
    } else if lower.contains("destruction") {
        "destroyed".to_string()
    } else if lower.contains("read") {
        "read".to_string()
    } else {
        lower
    }
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_terraform_apply_output(trimmed) {
        return None;
    }

    let re_tf_apply_action =
        Regex::new(r"^(\S+):\s+(Creating|Modifying|Destroying|Reading)\.\.\.\s*$").ok()?;
    let re_tf_apply_complete = Regex::new(
        r"^(\S+):\s+(Creation|Modifications|Destruction|Read)\s+complete\s+after\s+(\S+)",
    )
    .ok()?;
    let re_tf_apply_still =
        Regex::new(r"(?i)still\s+(creating|modifying|destroying|reading)").ok()?;
    let re_tf_apply_summary = Regex::new(
        r"Apply complete!\s+Resources:\s+(\d+)\s+added,\s+(\d+)\s+changed,\s+(\d+)\s+destroyed",
    )
    .ok()?;
    let re_tf_apply_error = Regex::new(r"(?i)^(error|warning)\b").ok()?;
    let re_tf_apply_error_colon = Regex::new(r"(?i)error:").ok()?;
    let re_tf_destroy_summary =
        Regex::new(r"Destroy complete!\s+Resources:\s+(\d+)\s+destroyed").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut resources = Vec::new();
    let mut summary = String::new();
    let mut errors = Vec::new();
    let mut completed: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut in_progress: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();

    for line in &lines {
        let trimmed = line.trim();

        // Skip "Still creating..." progress lines
        if re_tf_apply_still.is_match(trimmed) {
            continue;
        }

        // Capture apply summary
        if let Some(caps) = re_tf_apply_summary.captures(trimmed) {
            summary = format!(
                "Apply complete! Resources: {} added, {} changed, {} destroyed",
                &caps[1], &caps[2], &caps[3]
            );
            continue;
        }

        // Capture destroy summary
        if let Some(caps) = re_tf_destroy_summary.captures(trimmed) {
            summary = format!("Destroy complete! Resources: {} destroyed", &caps[1]);
            continue;
        }

        // Capture action start
        if let Some(caps) = re_tf_apply_action.captures(trimmed) {
            in_progress.insert(caps[1].to_string(), caps[2].to_lowercase());
            continue;
        }

        // Capture completion with timing
        if let Some(caps) = re_tf_apply_complete.captures(trimmed) {
            let resource = caps[1].to_string();
            let action = map_tf_apply_action(&caps[2]);
            let timing = caps[3].to_string();
            completed.insert(resource.clone(), format!("{action} ({timing})"));
            in_progress.remove(&resource);
            continue;
        }

        // Capture errors
        if re_tf_apply_error.is_match(trimmed) || re_tf_apply_error_colon.is_match(trimmed) {
            errors.push(trimmed.to_string());
        }
    }

    // Build resource lines from completed actions
    for (resource, info) in &completed {
        resources.push(format!("{resource}: {info}"));
    }

    // Add in-progress resources that never completed (likely errors)
    for (resource, action) in &in_progress {
        if !completed.contains_key(resource) {
            resources.push(format!("{resource}: {action} (incomplete)"));
        }
    }

    let mut out = Vec::new();

    for r in &resources {
        out.push(r.clone());
    }

    if !errors.is_empty() {
        out.push(String::new());
        for e in &errors {
            out.push(e.clone());
        }
    }

    if !summary.is_empty() {
        out.push(String::new());
        out.push(summary);
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
