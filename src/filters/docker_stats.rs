fn looks_like_docker_stats_output(output: &str) -> bool {
    output.contains("CONTAINER ID") || output.contains("NAME") && output.contains("CPU %")
}

fn extract_column(line: &str, start: usize, end: usize) -> String {
    if start >= line.len() {
        return String::new();
    }
    let end = if end > line.len() { line.len() } else { end };
    line[start..end].trim().to_string()
}

#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_docker_stats_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.len() < 2 {
        return None;
    }

    let header = lines[0];
    let name_idx = header.find("NAME")?;
    let cpu_idx = header.find("CPU %")?;
    let mem_idx = header.find("MEM USAGE")?;
    let pids_idx = header.find("PIDS");

    let mem_perc_idx = header.find("MEM %");
    let mem_bound = mem_perc_idx.unwrap_or(pids_idx.unwrap_or(header.len()));

    let mut out = Vec::new();
    let mut count = 0;
    for line in &lines[1..] {
        if line.trim().is_empty() {
            continue;
        }
        count += 1;

        let name = extract_column(line, name_idx, cpu_idx);
        let cpu = extract_column(line, cpu_idx, mem_idx);
        let mem_raw = extract_column(line, mem_idx, mem_bound);
        let mem = if let Some(slash_idx) = mem_raw.find('/') {
            mem_raw[..slash_idx].trim().to_string()
        } else {
            mem_raw
        };

        let pids = if let Some(pi) = pids_idx {
            extract_column(line, pi, line.len())
        } else {
            String::new()
        };

        let entry = format!("{name} {cpu} {mem}");
        let entry = if pids.is_empty() {
            entry
        } else {
            format!("{entry} pids:{pids}")
        };
        out.push(entry);
    }

    if count == 0 {
        return Some("no containers".to_string());
    }

    out.push(format!("{count} containers"));
    Some(out.join("\n"))
}
