#[must_use]
pub fn git_status(output: &str) -> Option<String> {
    if !looks_like_git_status(output) {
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

#[must_use]
pub fn git_log(output: &str) -> Option<String> {
    if !looks_like_git_log(output) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 5 {
        return None;
    }

    let first = lines.iter().take(3).copied().collect::<Vec<_>>().join("\n");
    let hidden = lines.len() - 3;

    Some(format!("{first}\n... {hidden} commits hidden ..."))
}

#[must_use]
pub fn git_diff(output: &str) -> Option<String> {
    if !looks_like_git_diff(output) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 20 {
        return None;
    }

    let first = lines
        .iter()
        .take(10)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let last = lines
        .iter()
        .skip(lines.len() - 10)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let hidden = lines.len() - 20;

    Some(format!(
        "{first}\n... {hidden} diff lines hidden ...\n{last}"
    ))
}

#[must_use]
pub fn docker_ps(output: &str) -> Option<String> {
    if !looks_like_docker_ps(output) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 5 {
        return None;
    }

    let header = lines.first().copied().unwrap_or("");
    let first_row = lines.get(1).copied().unwrap_or("");
    let hidden = lines.len() - 2;

    Some(format!(
        "{header}\n{first_row}\n... {hidden} containers hidden ..."
    ))
}

#[must_use]
pub fn docker_build(output: &str) -> Option<String> {
    if !looks_like_docker_build(output) {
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

    Some(format!(
        "{first}\n... {hidden} build steps hidden ...\n{last}"
    ))
}

#[must_use]
pub fn npm_install(output: &str) -> Option<String> {
    if !looks_like_npm_install(output) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 5 {
        return None;
    }

    let summary = lines
        .iter()
        .filter(|l| l.contains("added") || l.contains("up to date"))
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let hidden = lines.len() - summary.lines().count();

    Some(format!("{summary}\n... {hidden} lines hidden ..."))
}

#[must_use]
pub fn npm_test(output: &str) -> Option<String> {
    if !looks_like_npm_test(output) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 10 {
        return None;
    }

    let summary = lines
        .iter()
        .filter(|l| l.contains("PASS") || l.contains("FAIL") || l.contains("Tests:"))
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let hidden = lines.len() - summary.lines().count();

    Some(format!("{summary}\n... {hidden} test lines hidden ..."))
}

#[must_use]
pub fn cargo_build(output: &str) -> Option<String> {
    if !looks_like_cargo_build(output) {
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

    Some(format!(
        "{first}\n... {hidden} build lines hidden ...\n{last}"
    ))
}

#[must_use]
pub fn cargo_test(output: &str) -> Option<String> {
    if !looks_like_cargo_test(output) {
        return None;
    }

    let lines: Vec<&str> = output.lines().collect();
    if lines.len() <= 10 {
        return None;
    }

    let summary = lines
        .iter()
        .filter(|l| l.contains("test result:") || l.contains("passed"))
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let hidden = lines.len() - summary.lines().count();

    Some(format!("{summary}\n... {hidden} test lines hidden ..."))
}

fn looks_like_git_status(output: &str) -> bool {
    output.contains("On branch") || output.contains("Changes") || output.contains("modified:")
}

fn looks_like_git_log(output: &str) -> bool {
    output.contains("commit ") || output.contains("Author:") || output.contains("Date:")
}

fn looks_like_git_diff(output: &str) -> bool {
    output.contains("diff --git")
        || output.contains("+++")
        || output.contains("---")
        || output.contains("@@")
}

fn looks_like_docker_ps(output: &str) -> bool {
    output.contains("CONTAINER") || output.contains("IMAGE") || output.contains("STATUS")
}

fn looks_like_docker_build(output: &str) -> bool {
    output.to_lowercase().contains("step") || output.contains('#')
}

fn looks_like_npm_install(output: &str) -> bool {
    output.contains("added") || output.contains("npm") || output.contains("packages")
}

fn looks_like_npm_test(output: &str) -> bool {
    output.contains("PASS") || output.contains("FAIL") || output.contains("Tests:")
}

fn looks_like_cargo_build(output: &str) -> bool {
    output.contains("Compiling") || output.contains("Finished") || output.contains("cargo")
}

fn looks_like_cargo_test(output: &str) -> bool {
    output.contains("test result:") || output.contains("running") || output.contains("cargo test")
}
