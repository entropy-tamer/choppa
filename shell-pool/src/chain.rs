use crate::executor::{CommandExecutor, CommandResult, ExecutorError};
use std::process::Command;
use std::time::Duration;

#[cfg(feature = "tokio-runtime")]
use tokio::task::spawn_blocking;

/// Represents a single shell command with its arguments
/// 
/// Used for command chaining, pipeline execution, and DAG nodes.
/// The command field is the executable name, and args are the arguments to pass.
#[derive(Debug, Clone)]
pub struct ChainCommand {
    pub command: String,
    pub args: Vec<String>,
}

impl ChainCommand {
    /// Creates a new ChainCommand instance
    /// 
    /// Initializes a ChainCommand with the given command and arguments.
    pub fn new(command: String, args: Vec<String>) -> Self {
        Self { command, args }
    }
}

/// Executes commands sequentially, returning results for each command
/// 
/// Commands are executed in order, with each command running to completion
/// before the next one starts. All results are collected and returned.
pub struct CommandChain {
    executor: CommandExecutor,
    commands: Vec<ChainCommand>,
}

impl CommandChain {
    /// Creates a new CommandChain instance
    /// 
    /// Initializes a CommandChain with the given executor.
    pub fn new(executor: CommandExecutor) -> Self {
        Self {
            executor,
            commands: Vec::new(),
        }
    }
    
    /// Adds a command to the chain
    /// 
    /// Appends a new command to the end of the chain.
    pub fn add_command(&mut self, command: String, args: Vec<String>) -> &mut Self {
        self.commands.push(ChainCommand::new(command, args));
        self
    }
    
    /// Executes the command chain
    /// 
    /// Runs each command in the chain sequentially, collecting results.
    pub async fn execute(&self) -> Result<Vec<CommandResult>, ExecutorError> {
        let mut results = Vec::new();
        
        for cmd in &self.commands {
            let args: Vec<&str> = cmd.args.iter().map(|s| s.as_str()).collect();
            let result = self.executor.execute(&cmd.command, &args).await?;
            results.push(result);
        }
        
        Ok(results)
    }
    
    /// Executes the command chain with a timeout
    /// 
    /// Runs each command in the chain sequentially, collecting results, with a timeout.
    pub async fn execute_with_timeout(
        &self,
        timeout: Duration,
    ) -> Result<Vec<CommandResult>, ExecutorError> {
        let mut results = Vec::new();
        
        for cmd in &self.commands {
            let args: Vec<&str> = cmd.args.iter().map(|s| s.as_str()).collect();
            let result = self.executor.execute_with_timeout(&cmd.command, &args, timeout).await?;
            results.push(result);
        }
        
        Ok(results)
    }
}

/// Executes commands with Unix pipe semantics (stdout to stdin)
/// 
/// Uses shell interpretation to construct a piped command string like "cmd1 | cmd2".
/// Only supported in tokio runtime due to blocking spawn_blocking requirements.
/// The executor field is kept for future use with true async pipe implementation.
pub struct Pipeline {
    #[allow(dead_code)]
    executor: CommandExecutor,
    commands: Vec<ChainCommand>,
}

impl Pipeline {
    /// Creates a new Pipeline instance
    /// 
    /// Initializes a Pipeline with the given executor.
    pub fn new(executor: CommandExecutor) -> Self {
        Self {
            executor,
            commands: Vec::new(),
        }
    }
    
    /// Adds a command to the pipeline
    /// 
    /// Appends a new command to the end of the pipeline.
    pub fn add_command(mut self, command: String, args: Vec<String>) -> Self {
        self.commands.push(ChainCommand::new(command, args));
        self
    }
    
    /// Execute pipeline with Unix pipe semantics
    /// 
    /// Constructs a shell command string joining commands with " | " pipe operator.
    /// Uses sh -c to interpret the piped command, enabling true Unix pipe behavior.
    /// Returns a single CommandResult with the combined output of the pipeline.
    pub async fn execute(&self) -> Result<CommandResult, ExecutorError> {
        if self.commands.is_empty() {
            return Err(ExecutorError::ExecutionFailed("Pipeline has no commands".to_string()));
        }
        
        let commands = self.commands.clone();
        let start = std::time::Instant::now();
        
        #[cfg(feature = "tokio-runtime")]
        {
            spawn_blocking(move || {
                let shell_command = commands.iter()
                    .map(|cmd| {
                        if cmd.args.is_empty() {
                            cmd.command.clone()
                        } else {
                            let args: String = cmd.args.iter()
                                .map(|a| shlex::try_quote(a).unwrap_or_else(|_| a.clone().into()).to_string())
                                .collect::<Vec<_>>()
                                .join(" ");
                            format!("{} {}", cmd.command, args)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" | ");
                
                let output = Command::new("sh")
                    .arg("-c")
                    .arg(&shell_command)
                    .output()
                    .map_err(|e| ExecutorError::ExecutionFailed(format!("Failed to execute pipeline: {}", e)))?;
                
                let duration = start.elapsed();
                let duration_ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
                
                Ok(CommandResult {
                    exit_code: output.status.code().unwrap_or(1),
                    stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                    #[cfg(feature = "compression")]
                    stdout_compressed: None,
                    #[cfg(feature = "compression")]
                    stderr_compressed: None,
                    duration_ms,
                    timed_out: false,
                })
            }).await.map_err(|e| ExecutorError::ExecutionFailed(format!("Task join error: {}", e)))?
        }
        
        #[cfg(feature = "smol-runtime")]
        {
            Err(ExecutorError::ExecutionFailed("Pipeline not supported in smol runtime".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_chain_command_creation() {
        let cmd = ChainCommand::new("echo".to_string(), vec!["hello".to_string()]);
        assert_eq!(cmd.command, "echo");
        assert_eq!(cmd.args, vec!["hello"]);
    }
}
