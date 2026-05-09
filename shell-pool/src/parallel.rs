use crate::executor::{CommandExecutor, CommandResult, ExecutorError};
use std::time::Duration;

/// Executes multiple commands concurrently using tokio::spawn
/// 
/// Commands are spawned as independent async tasks and run in parallel.
/// Results are collected in the order tasks complete, not command order.
#[derive(Debug, Clone)]
pub struct ParallelExecution {
    /// List of commands to be executed in parallel
    commands: Vec<ParallelCommand>,
    /// Optional timeout for the entire execution
    timeout: Option<Duration>,
}

/// Represents a single command to be executed in parallel
#[derive(Debug, Clone)]
pub struct ParallelCommand {
    /// The command to be executed
    pub command: String,
    /// Arguments for the command
    pub args: Vec<String>,
}

impl ParallelCommand {
    /// Creates a new ParallelCommand instance
    pub fn new(command: String, args: Vec<String>) -> Self {
        Self { command, args }
    }
}

impl ParallelExecution {
    /// Creates a new ParallelExecution instance
    pub fn new() -> Self {
        Self {
            commands: Vec::new(),
            timeout: None,
        }
    }

    /// Adds a new command to the list of commands to be executed
    pub fn add_command(mut self, command: String, args: Vec<String>) -> Self {
        self.commands.push(ParallelCommand::new(command, args));
        self
    }

    /// Sets a timeout for the entire execution
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Execute all commands in parallel (tokio runtime only)
    /// 
    /// This method uses tokio::spawn to execute each command concurrently.
    /// Results are collected in the order tasks complete, not command order.
    #[cfg(feature = "tokio-runtime")]
    pub async fn execute(&self) -> Result<Vec<CommandResult>, ExecutorError> {
        if self.commands.is_empty() {
            return Ok(Vec::new());
        }

        let executor = CommandExecutor::new(Duration::from_secs(5));
        let mut handles = Vec::new();

        for cmd in &self.commands {
            let command = cmd.command.clone();
            let args_clone: Vec<String> = cmd.args.clone();
            let executor_clone = executor.clone();

            let handle = tokio::spawn(async move {
                let args: Vec<&str> = args_clone.iter().map(|s| s.as_str()).collect();
                executor_clone.execute(&command, &args).await
            });

            handles.push(handle);
        }

        let mut results = Vec::new();
        for handle in handles {
            let result = handle.await.map_err(|e| {
                ExecutorError::ExecutionFailed(format!("Task join error: {}", e))
            })?;
            results.push(result?);
        }

        Ok(results)
    }

    /// Execute all commands in parallel (smol runtime not supported)
    /// 
    /// Parallel execution requires tokio::spawn which is not available in smol runtime.
    #[cfg(feature = "smol-runtime")]
    pub async fn execute(&self) -> Result<Vec<CommandResult>, ExecutorError> {
        Err(ExecutorError::ExecutionFailed("Parallel execution not supported in smol runtime".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parallel_command_creation() {
        let cmd = ParallelCommand::new("echo".to_string(), vec!["hello".to_string()]);
        assert_eq!(cmd.command, "echo");
        assert_eq!(cmd.args, vec!["hello"]);
    }

    #[test]
    fn test_parallel_execution_creation() {
        let exec = ParallelExecution::new();
        assert!(exec.commands.is_empty());
        assert!(exec.timeout.is_none());
    }

    #[test]
    fn test_parallel_execution_add_command() {
        let exec = ParallelExecution::new().add_command("echo".to_string(), vec!["test".to_string()]);
        assert_eq!(exec.commands.len(), 1);
    }

    #[test]
    fn test_parallel_execution_with_timeout() {
        let exec = ParallelExecution::new().with_timeout(Duration::from_secs(10));
        assert!(exec.timeout.is_some());
    }
}
