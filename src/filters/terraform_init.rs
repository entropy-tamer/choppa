use regex::Regex;

fn looks_like_terraform_init_output(output: &str) -> bool {
    output.contains("Installing") || output.contains("Terraform has been successfully initialized")
}

#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_terraform_init_output(trimmed) {
        return None;
    }

    let re_tf_init_installing = Regex::new(r"(?i)-\s+installing\s+(\S+)\s+(v\S+)").ok()?;
    let re_tf_init_installed = Regex::new(r"(?i)-\s+installed\s+(\S+)\s+(v\S+)").ok()?;
    let re_tf_init_success = Regex::new(r"(?i)terraform has been successfully initialized").ok()?;
    let re_tf_init_error = Regex::new(r"(?i)^(error|warning)\b").ok()?;
    let re_tf_init_error_colon = Regex::new(r"(?i)error:").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut providers: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut success = false;
    let mut errors = Vec::new();

    for line in &lines {
        let trimmed = line.trim();

        // Capture installed providers (prefer "Installed" over "Installing")
        if let Some(caps) = re_tf_init_installed.captures(trimmed) {
            providers.insert(caps[1].to_string(), caps[2].to_string());
            continue;
        }

        // Capture installing providers (only if not already installed)
        if let Some(caps) = re_tf_init_installing.captures(trimmed) {
            if !providers.contains_key(&caps[1]) {
                providers.insert(caps[1].to_string(), caps[2].to_string());
            }
            continue;
        }

        // Capture success
        if re_tf_init_success.is_match(trimmed) {
            success = true;
            continue;
        }

        // Capture errors
        if re_tf_init_error.is_match(trimmed) || re_tf_init_error_colon.is_match(trimmed) {
            errors.push(trimmed.to_string());
        }
    }

    let mut out = Vec::new();

    if !providers.is_empty() {
        let mut provider_list: Vec<_> = providers.iter().collect();
        provider_list.sort_by_key(|(k, _)| *k);
        for (provider, version) in provider_list {
            out.push(format!("{provider} {version}"));
        }
    }

    if !errors.is_empty() {
        out.push(String::new());
        for e in &errors {
            out.push(e.clone());
        }
    }

    if success {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.push("Terraform has been successfully initialized!".to_string());
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
