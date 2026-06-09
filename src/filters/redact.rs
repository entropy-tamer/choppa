use regex::Regex;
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

#[must_use] 
pub fn redact_headers(output: &str) -> String {
    SENSITIVE_HEADERS_RE.replace_all(output, "${1}${2}: [REDACTED]").to_string()
}

pub fn redact_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut new_map = serde_json::Map::new();
            for (key, val) in map {
                if is_sensitive_key(key) {
                    new_map.insert(key.clone(), serde_json::Value::String("[REDACTED]".to_string()));
                } else if key.eq_ignore_ascii_case("env") || key.eq_ignore_ascii_case("environment") {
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
    SENSITIVE_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

fn redact_env_list(value: &serde_json::Value) -> serde_json::Value {
    if let serde_json::Value::Array(arr) = value {
        let new_arr: Vec<serde_json::Value> = arr
            .iter()
            .map(|item| {
                if let serde_json::Value::String(s) = item {
                    if let Some((key, _)) = s.split_once('=') {
                        if is_sensitive_key(key) {
                            serde_json::Value::String(format!("{key}=[REDACTED]"))
                        } else {
                            item.clone()
                        }
                    } else {
                        item.clone()
                    }
                } else {
                    item.clone()
                }
            })
            .collect();
        serde_json::Value::Array(new_arr)
    } else {
        redact_json(value)
    }
}
