use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

static SENSITIVE_KEYWORDS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    vec![
        "authorization",
        "cookie",
        "set-cookie",
        "x-auth-token",
        "x-api-key",
        "api-key",
        "api_key",
        "proxy-authorization",
        "password",
        "secret",
        "token",
        "apikey",
        "access-token",
        "session",
        "x-csrf-token",
        "private_key",
        "client_secret",
        "db_password",
    ]
});

static SENSITIVE_HEADERS_RE: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"(?mi)^([<>* ]*)({})(:).*$", SENSITIVE_KEYWORDS.join("|"));
    Regex::new(&pattern).expect("operation should succeed")
});

static PRIVATE_KEY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)-----BEGIN [^\r\n]+ PRIVATE KEY-----.*?-----END [^\r\n]+ PRIVATE KEY-----")
        .expect("operation should succeed")
});

static KNOWN_TOKEN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:AKIA[0-9A-Z]{16}|gh[pousr]_[A-Za-z0-9]{36,}|xox[baprs]-[A-Za-z0-9-]{10,})\b")
        .expect("operation should succeed")
});

static JWT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}")
        .expect("operation should succeed")
});

static BEARER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)((?:authorization|proxy-authorization)\s*:\s*bearer\s+)[A-Za-z0-9._~+/=-]{12,}",
    )
    .expect("operation should succeed")
});

static QUOTED_ASSIGNMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)((?:password|passwd|secret|token|api[_-]?key|client[_-]?secret|private[_-]?key|signing[_-]?key|jwt[_-]?secret(?:[_-][a-z0-9]+)*)\s*[:=]\s*)(["'])([^"']{6,})(["'])"#)
        .expect("operation should succeed")
});

static UNQUOTED_ASSIGNMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)((?:password|passwd|secret|token|api[_-]?key|client[_-]?secret|private[_-]?key|signing[_-]?key|jwt[_-]?secret(?:[_-][a-z0-9]+)*)\s*[:=]\s*)[^\s\"',;}\]]{6,}"#)
        .expect("operation should succeed")
});

static JSON_ASSIGNMENT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(\"[^\"]*(?:password|passwd|secret|token|api[_-]?key|client[_-]?secret|private[_-]?key|signing[_-]?key|jwt[_-]?secret(?:[_-][a-z0-9]+)*)[^\"]*\"\s*:\s*\")([^\"]*)(\")"#)
        .expect("operation should succeed")
});

static DEFAULT_SECRET_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(\bdefault\s*\(\s*["'])[^"']{6,}(["']\s*\))"#)
        .expect("operation should succeed")
});

static URL_CREDENTIALS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(https?://[^/\s:@]+:)[^@\s/]+@").expect("operation should succeed")
});

static ENVIRONMENT_VALUE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)^([A-Z0-9_]*(?:KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|PRIVATE|AUTH|COOKIE|SESSION|VAULT)[A-Z0-9_]*=)\S+$")
        .expect("operation should succeed")
});

static CREDENTIAL_COLUMN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b(client_id|client_secret|password|token|api_key)\s*(=|\||,|;|:|\t)\s*([^\s|,;=]*[0-9$][^\s|,;=]{5,})"#,
    )
    .expect("operation should succeed")
});

static BCRYPT_HASH_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\$2[aby]\$\d{2}\$[./A-Za-z0-9]{53}").expect("operation should succeed")
});

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SanitizeReport {
    pub count: usize,
    pub kinds: BTreeMap<String, usize>,
}

#[derive(Debug, Clone)]
pub struct SanitizeResult {
    pub text: String,
    pub report: SanitizeReport,
}

impl SanitizeReport {
    fn record(&mut self, kind: &str) {
        self.count += 1;
        *self.kinds.entry(kind.to_string()).or_insert(0) += 1;
    }
}

/// Apply one redaction pattern in place, rewriting only if it matches.
///
/// `Regex::replace_all` always produces a fresh `String`, so the obvious
/// implementation of `sanitize_text` copied the entire payload ten times on
/// every call — including the overwhelmingly common case where none of the ten
/// patterns match, which is every build log, test run and `git` command anyone
/// actually runs. On a 70 KB `git log` that is ~700 KB of copying to discover
/// there was nothing to redact.
///
/// `is_match` scans without allocating, and the rewrite happens only when
/// there is something to replace. The caller keeps one `String` for the whole
/// chain, so a clean payload costs one copy instead of ten and a payload with
/// one secret costs one copy plus the one rewrite that was actually needed.
fn apply_in_place<F>(
    text: &mut String,
    pattern: &Regex,
    kind: &str,
    report: &mut SanitizeReport,
    replacement: F,
) where
    F: Fn(&Captures<'_>) -> String,
{
    if !pattern.is_match(text) {
        return;
    }
    *text = pattern
        .replace_all(text, |captures: &Captures<'_>| {
            report.record(kind);
            replacement(captures)
        })
        .into_owned();
}

#[must_use]
pub fn redact_headers(output: &str) -> String {
    SENSITIVE_HEADERS_RE
        .replace_all(output, "${1}${2}: [REDACTED]")
        .to_string()
}

pub fn redact_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut new_map = serde_json::Map::new();
            for (key, val) in map {
                if is_sensitive_key(key) {
                    new_map.insert(
                        key.clone(),
                        serde_json::Value::String("[REDACTED]".to_string()),
                    );
                } else if key.eq_ignore_ascii_case("env") || key.eq_ignore_ascii_case("environment")
                {
                    new_map.insert(key.clone(), redact_env_list(val));
                } else {
                    new_map.insert(key.clone(), redact_json(val));
                }
            }
            serde_json::Value::Object(new_map)
        }
        serde_json::Value::Array(arr) => {
            let new_arr: Vec<serde_json::Value> = arr.iter().map(redact_json).collect();
            serde_json::Value::Array(new_arr)
        }
        _ => value.clone(),
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    SENSITIVE_KEYWORDS
        .iter()
        .any(|keyword| lower.contains(keyword))
}

fn redact_env_list(value: &serde_json::Value) -> serde_json::Value {
    if let serde_json::Value::Array(arr) = value {
        let new_arr: Vec<serde_json::Value> = arr
            .iter()
            .map(|item| {
                if let serde_json::Value::String(s) = item
                    && let Some((key, _)) = s.split_once('=')
                    && is_sensitive_key(key)
                {
                    return serde_json::Value::String(format!("{key}=[REDACTED]"));
                }
                item.clone()
            })
            .collect();
        serde_json::Value::Array(new_arr)
    } else {
        redact_json(value)
    }
}

/// Remove high-confidence credentials and internal secrets from arbitrary text.
///
/// This function intentionally does not return matched values in its report.
/// Callers may use the redacted text for model context, while retaining the
/// report for metadata-only audit records.
#[must_use]
pub fn sanitize_text(text: &str) -> SanitizeResult {
    let mut report = SanitizeReport::default();
    let mut result = text.to_string();

    apply_in_place(
        &mut result,
        &PRIVATE_KEY_RE,
        "private-key",
        &mut report,
        |_| "[REDACTED:private-key]".to_string(),
    );
    apply_in_place(
        &mut result,
        &KNOWN_TOKEN_RE,
        "known-token",
        &mut report,
        |_| "[REDACTED:token]".to_string(),
    );
    apply_in_place(&mut result, &JWT_RE, "jwt", &mut report, |_| {
        "[REDACTED:jwt]".to_string()
    });
    apply_in_place(
        &mut result,
        &BEARER_RE,
        "bearer-token",
        &mut report,
        |captures| format!("{}[REDACTED:token]", &captures[1]),
    );
    apply_in_place(
        &mut result,
        &QUOTED_ASSIGNMENT_RE,
        "credential-assignment",
        &mut report,
        |captures| {
            format!(
                "{}{}[REDACTED:credential]{}",
                &captures[1], &captures[2], &captures[4]
            )
        },
    );
    apply_in_place(
        &mut result,
        &UNQUOTED_ASSIGNMENT_RE,
        "credential-assignment",
        &mut report,
        |captures| format!("{}[REDACTED:credential]", &captures[1]),
    );
    apply_in_place(
        &mut result,
        &JSON_ASSIGNMENT_RE,
        "json-credential",
        &mut report,
        |captures| format!("{}[REDACTED:credential]{}", &captures[1], &captures[3]),
    );
    apply_in_place(
        &mut result,
        &DEFAULT_SECRET_RE,
        "default-secret",
        &mut report,
        |captures| format!("{}[REDACTED:default]{}", &captures[1], &captures[2]),
    );
    apply_in_place(
        &mut result,
        &URL_CREDENTIALS_RE,
        "url-credentials",
        &mut report,
        |captures| format!("{}[REDACTED:credentials]@", &captures[1]),
    );
    apply_in_place(
        &mut result,
        &ENVIRONMENT_VALUE_RE,
        "environment-value",
        &mut report,
        |captures| format!("{}[REDACTED:environment]", &captures[1]),
    );
    apply_in_place(
        &mut result,
        &CREDENTIAL_COLUMN_RE,
        "credential-column",
        &mut report,
        |captures| format!("{}{}[REDACTED:credential]", &captures[1], &captures[2]),
    );
    apply_in_place(
        &mut result,
        &BCRYPT_HASH_RE,
        "bcrypt-hash",
        &mut report,
        |_| "[REDACTED:bcrypt]".to_string(),
    );

    SanitizeResult {
        text: result,
        report,
    }
}
