use crate::executor::{CommandExecutor, CommandResult, ExecutorError};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct WireGuardConfig {
    pub interface: String,
    pub peer_ip: String,
    pub peer_port: u16,
    pub local_ip: String,
    pub private_key: Option<String>,
    pub public_key: Option<String>,
}

impl WireGuardConfig {
    pub fn new(interface: String, peer_ip: String) -> Self {
        Self {
            interface,
            peer_ip,
            peer_port: 51820,
            local_ip: String::new(),
            private_key: None,
            public_key: None,
        }
    }
    
    pub fn with_peer_port(mut self, port: u16) -> Self {
        self.peer_port = port;
        self
    }
    
    pub fn with_local_ip(mut self, ip: String) -> Self {
        self.local_ip = ip;
        self
    }
    
    pub fn with_keys(mut self, private_key: String, public_key: String) -> Self {
        self.private_key = Some(private_key);
        self.public_key = Some(public_key);
        self
    }
}

pub struct WireGuardManager {
    config: WireGuardConfig,
    executor: CommandExecutor,
}

impl WireGuardManager {
    pub fn new(config: WireGuardConfig) -> Self {
        let executor = CommandExecutor::new(Duration::from_secs(30));
        Self { config, executor }
    }
    
    pub async fn up(&self) -> Result<CommandResult, ExecutorError> {
        let args = vec!["up", &self.config.interface];
        self.executor.execute("wg-quick", &args).await
    }
    
    pub async fn down(&self) -> Result<CommandResult, ExecutorError> {
        let args = vec!["down", &self.config.interface];
        self.executor.execute("wg-quick", &args).await
    }
    
    pub async fn status(&self) -> Result<CommandResult, ExecutorError> {
        let args = vec!["show", &self.config.interface];
        self.executor.execute("wg", &args).await
    }
    
    pub async fn ping_peer(&self) -> Result<CommandResult, ExecutorError> {
        let args = vec!["-c", "1", &self.config.peer_ip];
        self.executor.execute("ping", &args).await
    }
    
    pub async fn execute_over_tunnel(
        &self,
        command: &str,
        args: &[&str],
    ) -> Result<CommandResult, ExecutorError> {
        let full_command = format!("{} {}", command, args.join(" "));
        let user_host = format!("root@{}", &self.config.peer_ip);
        let ssh_args: Vec<String> = vec![
            user_host,
            "-p".to_string(),
            "22".to_string(),
            "-o".to_string(),
            "StrictHostKeyChecking=no".to_string(),
            "-o".to_string(),
            "UserKnownHostsFile=/dev/null".to_string(),
            full_command,
        ];
        let ssh_args_refs: Vec<&str> = ssh_args.iter().map(|s| s.as_str()).collect();
        self.executor.execute("ssh", &ssh_args_refs).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_wireguard_config_creation() {
        let config = WireGuardConfig::new("wg0".to_string(), "10.66.66.2".to_string());
        assert_eq!(config.interface, "wg0");
        assert_eq!(config.peer_ip, "10.66.66.2");
        assert_eq!(config.peer_port, 51820);
    }
    
    #[test]
    fn test_wireguard_config_with_peer_port() {
        let config = WireGuardConfig::new("wg0".to_string(), "10.66.66.2".to_string())
            .with_peer_port(51821);
        assert_eq!(config.peer_port, 51821);
    }
}
