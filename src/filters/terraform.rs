#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    if output.is_empty() {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 10 {
        return None;
    }

    let summary = lines
        .iter()
        .filter(|l| {
            l.contains("Plan:")
                || l.contains("Apply")
                || l.contains("complete")
                || l.contains("destroy")
        })
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let hidden = lines.len() - summary.lines().count();

    Some(format!("{summary}\n... {hidden} lines hidden ..."))
}
