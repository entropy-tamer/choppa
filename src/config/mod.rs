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
    pub disabled_commands: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: CompressionMode::Conservative,
            default_level: CompressionLevel::Medium,
            command_overrides: HashMap::new(),
            disabled_commands: Vec::new(),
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
}
