use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolConfig {
    pub pool_size: usize,
    pub idle_timeout: Duration,
    pub command_timeout: Duration,
    pub socket_path: Option<String>,
}

impl Default for PoolConfig {
    fn default() -> Self {
        Self {
            pool_size: 10,
            idle_timeout: Duration::from_secs(3600),
            command_timeout: Duration::from_secs(2),
            socket_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Config {
    pub pool: PoolConfig,
    pub debug: bool,
}

impl Config {
    pub fn from_env() -> Self {
        let pool_size = std::env::var("SHELL_POOL_SIZE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(10);
        
        let idle_timeout = std::env::var("SHELL_POOL_IDLE_TIMEOUT")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or_else(|| Duration::from_secs(3600), Duration::from_secs);
        
        let command_timeout = std::env::var("SHELL_POOL_COMMAND_TIMEOUT")
            .ok()
            .and_then(|s| s.parse().ok())
            .map_or_else(|| Duration::from_secs(2), Duration::from_secs);
        
        let socket_path = std::env::var("SHELL_POOL_SOCKET_PATH").ok();
        
        let debug = std::env::var("AGENT_HOOKS_DEBUG")
            .ok()
            .map_or_else(|| false, |s| s == "true");
        
        Self {
            pool: PoolConfig {
                pool_size,
                idle_timeout,
                command_timeout,
                socket_path,
            },
            debug,
        }
    }
}
