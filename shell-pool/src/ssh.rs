use crate::executor::{CommandExecutor, CommandResult, ExecutorError};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct SshConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub key_path: Option<String>,
}

impl SshConfig {
    pub fn new(host: String, username: String) -> Self {
        Self {
            host,
            port: 22,
            username,
            key_path: None,
        }
    }
    
    pub fn with_port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }
    
    pub fn with_key_path(mut self, key_path: String) -> Self {
        self.key_path = Some(key_path);
        self
    }
}

pub struct SshExecutor {
    config: SshConfig,
    executor: CommandExecutor,
}

impl SshExecutor {
    pub fn new(config: SshConfig) -> Self {
        let executor = CommandExecutor::new(Duration::from_secs(30));
        Self { config, executor }
    }
    
    pub async fn execute(&self, command: &str, args: &[&str]) -> Result<CommandResult, ExecutorError> {
        let ssh_cmd = self.build_ssh_command(command, args);
        let ssh_args: Vec<&str> = ssh_cmd.iter().map(|s| s.as_str()).collect();
        self.executor.execute("ssh", &ssh_args).await
    }
    
    pub async fn execute_with_timeout(
        &self,
        command: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandResult, ExecutorError> {
        let ssh_cmd = self.build_ssh_command(command, args);
        let ssh_args: Vec<&str> = ssh_cmd.iter().map(|s| s.as_str()).collect();
        self.executor.execute_with_timeout("ssh", &ssh_args, timeout).await
    }
    
    fn build_ssh_command(&self, command: &str, args: &[&str]) -> Vec<String> {
        let mut ssh_cmd = vec![
            format!("{}@{}", self.config.username, self.config.host),
            "-p".to_string(),
            self.config.port.to_string(),
        ];
        
        if let Some(key_path) = &self.config.key_path {
            ssh_cmd.push("-i".to_string());
            ssh_cmd.push(key_path.clone());
        }
        
        ssh_cmd.push("-o".to_string());
        ssh_cmd.push("StrictHostKeyChecking=no".to_string());
        
        ssh_cmd.push("-o".to_string());
        ssh_cmd.push("UserKnownHostsFile=/dev/null".to_string());
        
        let full_command = format!("{} {}", command, args.join(" "));
        ssh_cmd.push(full_command);
        
        ssh_cmd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_ssh_config_creation() {
        let config = SshConfig::new("example.com".to_string(), "user".to_string());
        assert_eq!(config.host, "example.com");
        assert_eq!(config.username, "user");
        assert_eq!(config.port, 22);
    }
    
    #[test]
    fn test_ssh_config_with_port() {
        let config = SshConfig::new("example.com".to_string(), "user".to_string())
            .with_port(2222);
        assert_eq!(config.port, 2222);
    }
}
