use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CompressionMode {
    Off,
    #[default]
    Conservative,
    Aggressive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CompressionLevel {
    None,
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandCompressionConfig {
    pub enabled: bool,
    pub level: CompressionLevel,
    pub custom_filters: Vec<String>,
}

impl Default for CommandCompressionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            level: CompressionLevel::Medium,
            custom_filters: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub enabled: bool,
    pub mode: CompressionMode,
    pub default_level: CompressionLevel,
    pub command_overrides: HashMap<String, CommandCompressionConfig>,
    /// Command-line prefixes for which the **command filters** are skipped.
    ///
    /// Filters only. The sanitize pass still runs, so a payload with anything
    /// to redact or strip still comes back under `filter_used: "sanitize"`.
    /// That is deliberate and predates any banner stripping: redaction and the
    /// escape-sequence pass are safety controls, and a formatting switch should
    /// not be a way to turn them off.
    pub disabled_commands: Vec<String>,
    /// Filter names that must not run, matched against the name dispatch
    /// selected (`ansible`, `vitest`, `auto_detect`, ...).
    ///
    /// [`CommandCompressionConfig::enabled`](Self::command_overrides) and
    /// [`disabled_commands`](Self::disabled_commands) are both keyed on the
    /// *command line*, so neither can express "do not run this filter, and do
    /// not stop running compression for these commands" -- the only way to
    /// turn one filter off today is to change the code and rebuild, which is
    /// not a toggle. This is the knob for that: the filter is skipped and the
    /// payload takes the generic `auto_detect` path, so the operator's other
    /// compression still applies to the same command.
    pub disabled_filters: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: CompressionMode::Conservative,
            default_level: CompressionLevel::Medium,
            command_overrides: HashMap::new(),
            disabled_commands: Vec::new(),
            disabled_filters: Vec::new(),
        }
    }
}

impl Config {
    #[must_use]
    pub fn is_command_enabled(&self, command: &str) -> bool {
        if !self.enabled {
            return false;
        }

        for disabled in &self.disabled_commands {
            if command.starts_with(disabled) {
                return false;
            }
        }

        true
    }

    #[must_use]
    pub fn get_command_config(&self, command: &str) -> CommandCompressionConfig {
        self.command_overrides
            .get(command)
            .cloned()
            .unwrap_or_else(|| CommandCompressionConfig {
                enabled: true,
                level: self.default_level,
                custom_filters: Vec::new(),
            })
    }

    /// May the filter dispatch called `name` run?
    #[must_use]
    pub fn is_filter_enabled(&self, name: &str) -> bool {
        !self.disabled_filters.iter().any(|f| f == name)
    }

    /// [`Config::default`] with the operator's toggles applied from the
    /// environment.
    ///
    /// The daemon that embeds choppa is a long-lived systemd user service with
    /// no config file and no reload path, so a library-level setting is not
    /// operable on its own: without this, the only way to change a
    /// [`Config`](Self) field is to rebuild the binary. Two variables, comma
    /// separated, both optional:
    ///
    /// - `CHOPPA_DISABLED_FILTERS` -- filter names, as reported in
    ///   `CompressionResult::filter_used`.
    /// - `CHOPPA_DISABLED_COMMANDS` -- command-line prefixes, the same
    ///   semantics as [`Config::disabled_commands`].
    ///
    /// Whitespace around a name is trimmed and empty entries dropped, because
    /// a trailing comma in a systemd `Environment=` line is an easy mistake to
    /// make and a silent no-op is the worst way for it to fail.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            disabled_filters: env_list("CHOPPA_DISABLED_FILTERS"),
            disabled_commands: env_list("CHOPPA_DISABLED_COMMANDS"),
            ..Self::default()
        }
    }
}

fn env_list(key: &str) -> Vec<String> {
    let Ok(value) = std::env::var(key) else {
        return Vec::new();
    };
    value
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(std::string::ToString::to_string)
        .collect()
}
