use regex::Regex;

fn looks_like_docker_build_output(output: &str) -> bool {
    output.contains("Step") || output.contains("Successfully built") || output.contains("writing image")
}

#[must_use] 
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_docker_build_output(trimmed) {
        return None;
    }

    let re_docker_build_step = Regex::new(r"(?i)^step\s+(\d+)/(\d+)\s*:").ok()?;
    let re_docker_built_id = Regex::new(r"(?i)^successfully built\s+(.+)").ok()?;
    let re_docker_tagged = Regex::new(r"(?i)^successfully tagged\s+(.+)").ok()?;
    let re_docker_build_warn = Regex::new(r"(?i)(warning|error|failed|denied|unauthorized)").ok()?;
    let re_docker_buildkit = Regex::new(r"(?i)#\d+\s+writing image\s+sha256:(\S+)").ok()?;
    let re_buildkit_step = Regex::new(r"^#\d+\s+\[(\d+)/(\d+)\]").ok()?;
    let re_buildkit_naming = Regex::new(r"(?i)#\d+\s+naming to\s+(.+)").ok()?;

    let lines: Vec<&str> = trimmed.lines().collect();

    let mut total_steps = 0;
    let mut completed_step = 0;
    let mut image_id = String::new();
    let mut image_tag = String::new();
    let mut warnings = Vec::new();

    for line in &lines {
        let trimmed = line.trim();

        // Classic docker build: Step N/M
        if let Some(caps) = re_docker_build_step.captures(trimmed) {
            let step = caps[1].parse::<i32>().unwrap_or(0);
            let total = caps[2].parse::<i32>().unwrap_or(0);
            if total > total_steps {
                total_steps = total;
            }
            if step > completed_step {
                completed_step = step;
            }
            continue;
        }

        // BuildKit step: #5 [2/10]
        if let Some(caps) = re_buildkit_step.captures(trimmed) {
            let step = caps[1].parse::<i32>().unwrap_or(0);
            let total = caps[2].parse::<i32>().unwrap_or(0);
            if total > total_steps {
                total_steps = total;
            }
            if step > completed_step {
                completed_step = step;
            }
            continue;
        }

        // Successfully built
        if let Some(caps) = re_docker_built_id.captures(trimmed) {
            image_id = caps[1].trim().to_string();
            continue;
        }

        // Successfully tagged
        if let Some(caps) = re_docker_tagged.captures(trimmed) {
            image_tag = caps[1].trim().to_string();
            continue;
        }

        // BuildKit: writing image
        if let Some(caps) = re_docker_buildkit.captures(trimmed) {
            let id = &caps[1];
            image_id = if id.len() > 12 { &id[..12] } else { id }.to_string();
            continue;
        }

        // BuildKit: naming to
        if let Some(caps) = re_buildkit_naming.captures(trimmed) {
            image_tag = caps[1].trim().to_string();
            continue;
        }

        // Warnings/errors
        if re_docker_build_warn.is_match(trimmed) {
            warnings.push(trimmed.to_string());
        }
    }

    let mut out = Vec::new();

    if total_steps > 0 {
        out.push(format!("{completed_step}/{total_steps} steps completed"));
    }

    if !warnings.is_empty() {
        out.push(String::new());
        out.extend(warnings);
    }

    if !image_tag.is_empty() {
        out.push(format!("image: {image_tag}"));
    } else if !image_id.is_empty() {
        out.push(format!("image: {image_id}"));
    }

    if out.is_empty() {
        return None;
    }

    Some(out.join("\n"))
}
