#[must_use]
pub fn compress(output: &str, _is_stderr: bool) -> Option<String> {
    if output.is_empty() {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 10 {
        return None;
    }

    let first = lines.iter().take(5).copied().collect::<Vec<_>>().join("\n");
    let last = lines
        .iter()
        .skip(lines.len() - 5)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let hidden = lines.len() - 10;

    Some(format!("{first}\n... {hidden} lines hidden ...\n{last}"))
}
