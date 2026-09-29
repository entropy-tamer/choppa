use regex::Regex;
use std::collections::HashMap;

fn is_aws_error(output: &str) -> bool {
    output.contains("An error occurred")
        || output.contains("AccessDenied")
        || output.contains("NoSuchBucket")
        || output.contains("NoSuchKey")
        || output.contains("InvalidParameterValue")
        || output.contains("UnauthorizedAccess")
        || (output.contains("\"Error\"") && output.contains("\"Code\""))
}

fn human_size(bytes: i64) -> String {
    if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / f64::from(1 << 30))
    } else if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / f64::from(1 << 20))
    } else if bytes >= 1 << 10 {
        format!("{:.1} KB", bytes as f64 / f64::from(1 << 10))
    } else {
        format!("{bytes} B")
    }
}

#[must_use]
pub fn compress_generic(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_aws_error(trimmed) {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        Some(crate::filters::json_compress::compress_json(value))
    } else {
        None
    }
}

#[must_use]
pub fn compress_s3_ls(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_aws_error(trimmed) {
        return None;
    }

    let re_s3_file =
        Regex::new(r"^\s*\d{4}-\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\s+(\d+)\s+(.+)$").ok()?;
    let re_s3_pre = Regex::new(r"^\s*PRE\s+(.+)$").ok()?;

    let lines: Vec<&str> = output.lines().collect();

    let mut prefixes: HashMap<String, PrefixStats> = HashMap::new();
    let mut prefix_order: Vec<String> = Vec::new();
    let mut other_lines = Vec::new();

    for line in &lines {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if let Some(caps) = re_s3_pre.captures(line) {
            other_lines.push(format!("PRE {}", &caps[1]));
            continue;
        }
        if let Some(caps) = re_s3_file.captures(line) {
            let size: i64 = caps[1].parse().unwrap_or(0);
            let file_path = &caps[2];
            let prefix = if let Some(idx) = file_path.find('/') {
                &file_path[..idx]
            } else {
                "."
            };
            let entry = prefixes.entry(prefix.to_string()).or_default();
            entry.count += 1;
            entry.total_size += size;
            if !prefix_order.contains(&prefix.to_string()) {
                prefix_order.push(prefix.to_string());
            }
        } else {
            other_lines.push(line.to_string());
        }
    }

    if prefixes.is_empty() {
        if other_lines.len() > 20 {
            let result = other_lines[..20].join("\n");
            return Some(format!(
                "{}\n... ({} more items)",
                result,
                other_lines.len() - 20
            ));
        }
        return Some(other_lines.join("\n"));
    }

    let mut out = Vec::new();
    if !other_lines.is_empty() {
        out.extend(other_lines);
    }
    prefix_order.sort();
    for prefix in &prefix_order {
        let s = prefixes.get(prefix).expect("operation should succeed");
        out.push(format!(
            "{}/ - {} files, {}",
            prefix,
            s.count,
            human_size(s.total_size)
        ));
    }
    if let Some(s) = prefixes.get(".") {
        out.pop();
        out.push(format!(
            "(root) - {} files, {}",
            s.count,
            human_size(s.total_size)
        ));
    }

    Some(out.join("\n"))
}

#[derive(Default)]
struct PrefixStats {
    count: i32,
    total_size: i64,
}

#[must_use]
pub fn compress_ec2_describe(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_aws_error(trimmed) {
        return None;
    }

    if let Ok(data) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(reservations) = data.get("Reservations").and_then(|v| v.as_array()) {
            let mut lines = Vec::new();
            for r in reservations {
                if let Some(res) = r.as_object() {
                    if let Some(instances) = res.get("Instances").and_then(|v| v.as_array()) {
                        for inst in instances {
                            if let Some(i) = inst.as_object() {
                                let id = i.get("InstanceId").and_then(|v| v.as_str()).unwrap_or("");
                                let itype =
                                    i.get("InstanceType").and_then(|v| v.as_str()).unwrap_or("");
                                let state = i
                                    .get("State")
                                    .and_then(|v| v.as_object())
                                    .and_then(|v| v.get("Name"))
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let name = extract_name_tag(i);
                                lines.push(format!("{id}  {state}  {itype}  {name}"));
                            }
                        }
                    }
                }
            }

            if lines.is_empty() {
                return Some("No instances found".to_string());
            }
            let header = format!("EC2 Instances ({}):", lines.len());
            return Some(format!("{}\n{}", header, lines.join("\n")));
        }
    }

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        Some(crate::filters::json_compress::compress_json(value))
    } else {
        None
    }
}

fn extract_name_tag(instance: &serde_json::Map<String, serde_json::Value>) -> String {
    if let Some(tags) = instance.get("Tags").and_then(|v| v.as_array()) {
        for tag in tags {
            if let Some(t) = tag.as_object() {
                if let Some(key) = t.get("Key").and_then(|v| v.as_str()) {
                    if key == "Name" {
                        return t
                            .get("Value")
                            .and_then(|v| v.as_str())
                            .unwrap_or("(no name)")
                            .to_string();
                    }
                }
            }
        }
    }
    "(no name)".to_string()
}

#[must_use]
pub fn compress_logs(output: &str, _is_stderr: bool) -> Option<String> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_aws_error(trimmed) {
        return None;
    }

    if let Ok(data) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(events) = data.get("events").and_then(|v| v.as_array()) {
            return Some(filter_log_events(events));
        }
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
            return Some(crate::filters::json_compress::compress_json(value));
        }
        return None;
    }

    Some(deduplicate_lines(trimmed))
}

fn filter_log_events(events: &[serde_json::Value]) -> String {
    let mut seen: HashMap<String, MsgCount> = HashMap::new();
    let mut order = Vec::new();

    for e in events {
        if let Some(ev) = e.as_object() {
            let mut msg = ev
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if let Some(idx) = msg.find(' ') {
                let candidate = &msg[..idx];
                if candidate.len() > 10 && (candidate.contains('T') || candidate.contains(':')) {
                    msg = msg[idx + 1..].to_string();
                }
            }
            if !msg.is_empty() {
                if !seen.contains_key(&msg) {
                    seen.insert(
                        msg.clone(),
                        MsgCount {
                            msg: msg.clone(),
                            count: 0,
                        },
                    );
                    order.push(msg.clone());
                }
                seen.get_mut(&msg).expect("operation should succeed").count += 1;
            }
        }
    }

    let mut lines = Vec::new();
    for key in &order {
        let mc = seen.get(key).expect("operation should succeed");
        if mc.count > 1 {
            lines.push(format!("[x{}] {}", mc.count, mc.msg));
        } else {
            lines.push(mc.msg.clone());
        }
    }

    let header = format!("Log events ({}):", order.len());
    format!("{}\n{}", header, lines.join("\n"))
}

struct MsgCount {
    msg: String,
    count: i32,
}

fn deduplicate_lines(raw: &str) -> String {
    let lines: Vec<&str> = raw.lines().collect();
    let mut seen: HashMap<String, LineCount> = HashMap::new();
    let mut order = Vec::new();

    for line in &lines {
        let trimmed = line.trim_end_matches('\r').trim();
        if !trimmed.is_empty() {
            if !seen.contains_key(trimmed) {
                seen.insert(
                    trimmed.to_string(),
                    LineCount {
                        line: trimmed.to_string(),
                        count: 0,
                    },
                );
                order.push(trimmed.to_string());
            }
            seen.get_mut(trimmed)
                .expect("operation should succeed")
                .count += 1;
        }
    }

    let mut out = Vec::new();
    for key in &order {
        let lc = seen.get(key).expect("operation should succeed");
        if lc.count > 1 {
            out.push(format!("[x{}] {}", lc.count, lc.line));
        } else {
            out.push(lc.line.clone());
        }
    }
    out.join("\n")
}

struct LineCount {
    line: String,
    count: i32,
}
