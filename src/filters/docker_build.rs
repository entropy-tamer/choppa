use regex::Regex;
use std::sync::LazyLock;

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_DOCKER_BUILD_STEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^step\s+(\d+)/(\d+)\s*:").expect("literal pattern for re_docker_build_step")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_DOCKER_BUILT_ID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^successfully built\s+(.+)").expect("literal pattern for re_docker_built_id")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_DOCKER_TAGGED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^successfully tagged\s+(.+)").expect("literal pattern for re_docker_tagged")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_DOCKER_BUILD_WARN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(warning|error|failed|denied|unauthorized)")
        .expect("literal pattern for re_docker_build_warn")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_DOCKER_BUILDKIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)#\d+\s+writing image\s+sha256:(\S+)")
        .expect("literal pattern for re_docker_buildkit")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_BUILDKIT_STEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^#\d+\s+\[(\d+)/(\d+)\]").expect("literal pattern for re_buildkit_step")
});

/// Compiled once. `Regex::new` costs tens of microseconds; building these
/// per call put a full automaton build inside every invocation, and for a
/// filter reached from `auto_detect` that is every unrecognised command.
static RE_BUILDKIT_NAMING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)#\d+\s+naming to\s+(.+)").expect("literal pattern for re_buildkit_naming")
});

fn looks_like_docker_build_output(output: &str) -> bool {
    // The previous guard accepted only `Step`, `Successfully built` and
    // `writing image`. Those are the *legacy* builder's strings. BuildKit has
    // been the default builder since Docker 23 and prints neither: it uses
    // `[builder 2/5] RUN ...` and terminates a failure with
    // `ERROR: failed to solve: process ... did not complete successfully`.
    // Measured 2026-09-27: a 4.5 KB BuildKit failure payload never reached this
    // filter and fell through to auto_detect, which is the first-five /
    // last-five window that discards diagnostics from the middle.
    output.contains("Step ")
        || output.contains("Successfully built")
        || output.contains("writing image")
        // BuildKit
        || output.contains("[builder ")
        || output.contains("ERROR: failed to solve")
        || output.contains("failed to compute cache key")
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

    let lines: Vec<&str> = trimmed.lines().collect();

    let mut total_steps = 0;
    let mut completed_step = 0;
    let mut image_id = String::new();
    let mut image_tag = String::new();
    let mut warnings = Vec::new();

    for line in &lines {
        let trimmed = line.trim();

        // Classic docker build: Step N/M
        if let Some(caps) = RE_DOCKER_BUILD_STEP.captures(trimmed) {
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
        if let Some(caps) = RE_BUILDKIT_STEP.captures(trimmed) {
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
        if let Some(caps) = RE_DOCKER_BUILT_ID.captures(trimmed) {
            image_id = caps[1].trim().to_string();
            continue;
        }

        // Successfully tagged
        if let Some(caps) = RE_DOCKER_TAGGED.captures(trimmed) {
            image_tag = caps[1].trim().to_string();
            continue;
        }

        // BuildKit: writing image
        if let Some(caps) = RE_DOCKER_BUILDKIT.captures(trimmed) {
            let id = &caps[1];
            image_id = if id.len() > 12 { &id[..12] } else { id }.to_string();
            continue;
        }

        // BuildKit: naming to
        if let Some(caps) = RE_BUILDKIT_NAMING.captures(trimmed) {
            image_tag = caps[1].trim().to_string();
            continue;
        }

        // Warnings/errors
        if RE_DOCKER_BUILD_WARN.is_match(trimmed) {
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
