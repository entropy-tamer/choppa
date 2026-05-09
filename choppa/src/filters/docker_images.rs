fn looks_like_docker_images_output(output: &str) -> bool {
    output.contains("REPOSITORY") || output.contains("IMAGE")
}

fn extract_column(line: &str, start: usize, end: usize) -> String {
    if start >= line.len() {
        return String::new();
    }
    let end = if end > line.len() { line.len() } else { end };
    line[start..end].trim().to_string()
}

pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !looks_like_docker_images_output(trimmed) {
        return None;
    }

    let lines: Vec<&str> = trimmed.lines().collect();
    if lines.is_empty() {
        return None;
    }

    // Skip warning lines at the top
    let mut start_idx = 0;
    while start_idx < lines.len() && lines[start_idx].trim().to_uppercase().starts_with("WARNING") {
        start_idx += 1;
    }
    if start_idx >= lines.len() {
        return None;
    }

    let header = lines[start_idx];

    // New format: IMAGE, ID, DISK USAGE, CONTENT SIZE, EXTRA
    if header.contains("DISK USAGE") {
        return filter_docker_images_new_format(&lines[start_idx..]);
    }

    // Classic format: REPOSITORY, TAG, IMAGE ID, CREATED, SIZE
    let repo_idx = header.find("REPOSITORY")?;
    let tag_idx = header.find("TAG")?;
    let size_idx = header.find("SIZE")?;

    let image_id_idx = header.find("IMAGE ID").unwrap_or(size_idx);

    let mut tagged = Vec::new();
    let mut none_entries = Vec::new();

    for line in &lines[start_idx + 1..] {
        if line.trim().is_empty() {
            continue;
        }

        let repo = extract_column(line, repo_idx, tag_idx);
        let tag = extract_column(line, tag_idx, image_id_idx);
        let size = extract_column(line, size_idx, line.len());

        if repo == "<none>" || tag == "<none>" {
            none_entries.push(format!("{}:{} {}", repo, tag, size));
            continue;
        }

        tagged.push(format!("{}:{} {}", repo, tag, size));
    }

    let mut result = if !tagged.is_empty() { tagged } else { none_entries };

    let total = tagged.len() + none_entries.len();
    if total == 0 {
        return None;
    }

    result.push(format!("{} images total", total));
    Some(result.join("\n"))
}

fn filter_docker_images_new_format(lines: &[&str]) -> Option<String> {
    let header = lines[0];
    let image_idx = header.find("IMAGE")?;
    let id_idx = header.find("ID")?;
    let disk_idx = header.find("DISK USAGE")?;
    let content_idx = header.find("CONTENT SIZE");

    // Use ID column to bound image name, fallback to diskIdx
    let name_end = match disk_idx {
        Some(disk_idx) => {
            if id_idx > image_idx {
                id_idx
            } else {
                disk_idx
            }
        }
        None => id_idx,
    };

    // Bound disk usage column end
    let disk_end = match content_idx {
        Some(content_idx) => {
            if content_idx > disk_idx {
                content_idx
            } else {
                header.len()
            }
        }
        None => header.len(),
    };

    let mut images = Vec::new();
    for line in &lines[1..] {
        if line.trim().is_empty() {
            continue;
        }
        let name = extract_column(line, image_idx, name_end).trim().to_string();
        let disk = extract_column(line, disk_idx, disk_end).trim().to_string();
        images.push(format!("{} {}", name, disk));
    }

    if images.is_empty() {
        return None;
    }

    images.push(format!("{} images total", images.len()));
    Some(images.join("\n"))
}
