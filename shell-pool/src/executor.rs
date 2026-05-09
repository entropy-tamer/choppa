use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use thiserror::Error;

#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;

#[cfg(feature = "tokio-runtime")]
use tokio::process::Command;

#[cfg(feature = "smol-runtime")]
use async_process::Command;

#[cfg(feature = "compression")]
use choppa::{Compressor, Config};

#[derive(Debug, Clone)]
pub struct CommandExecutor {
    default_timeout: Duration,
    #[cfg(feature = "compression")]
    compressor: Compressor,
}

#[derive(Debug, Error)]
pub enum ExecutorError {
    #[error("Command execution failed: {0}")]
    ExecutionFailed(String),
    
    #[error("Command timed out after {0:?}")]
    Timeout(Duration),
    
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    #[cfg(feature = "compression")]
    pub stdout_compressed: Option<String>,
    #[cfg(feature = "compression")]
    pub stderr_compressed: Option<String>,
    pub duration_ms: u64,
    pub timed_out: bool,
}

impl CommandExecutor {
    #[must_use]
    pub fn new(default_timeout: Duration) -> Self {
        Self {
            default_timeout,
            #[cfg(feature = "compression")]
            compressor: Compressor::new(Config::default()),
        }
    }

    #[cfg(feature = "compression")]
    #[must_use]
    pub fn with_compressor(default_timeout: Duration, config: Config) -> Self {
        Self {
            default_timeout,
            compressor: Compressor::new(config),
        }
    }
    
    pub async fn execute(&self, command: &str, args: &[&str]) -> Result<CommandResult, ExecutorError> {
        self.execute_with_timeout(command, args, self.default_timeout).await
    }
    
    pub async fn execute_with_timeout(
        &self,
        command: &str,
        args: &[&str],
        timeout_duration: Duration,
    ) -> Result<CommandResult, ExecutorError> {
        let start = Instant::now();
        
        let mut cmd = Command::new(command);
        cmd.args(args);
        
        #[cfg(feature = "tokio-runtime")]
        let output = tokio::time::timeout(timeout_duration, cmd.output()).await;
        
        #[cfg(feature = "smol-runtime")]
        let output = cmd.output().await;
        
        let _ = timeout_duration;
        
        let duration = start.elapsed();
        let duration_ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        
        #[cfg(feature = "tokio-runtime")]
        let result = match output {
            Ok(Ok(output)) => {
                let exit_code = output.status.code().unwrap_or_else(|| {
                    #[cfg(unix)]
                    {
                        128 + output.status.signal().unwrap_or(9)
                    }
                    #[cfg(not(unix))]
                    {
                        1
                    }
                });
                
                Ok(CommandResult {
                    exit_code,
                    stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                    #[cfg(feature = "compression")]
                    stdout_compressed: self.compress_output(command, &String::from_utf8_lossy(&output.stdout)),
                    #[cfg(feature = "compression")]
                    stderr_compressed: self.compress_output(command, &String::from_utf8_lossy(&output.stderr)),
                    duration_ms,
                    timed_out: false,
                })
            }
            Ok(Err(e)) => Err(ExecutorError::Io(e)),
            Err(_) => Ok(CommandResult {
                exit_code: -1,
                stdout: String::new(),
                stderr: String::new(),
                #[cfg(feature = "compression")]
                stdout_compressed: None,
                #[cfg(feature = "compression")]
                stderr_compressed: None,
                duration_ms,
                timed_out: true,
            }),
        };
        
        #[cfg(feature = "smol-runtime")]
        let result = match output {
            Ok(output) => {
                let exit_code = output.status.code().unwrap_or_else(|| {
                    #[cfg(unix)]
                    {
                        128 + output.status.signal().unwrap_or(9)
                    }
                    #[cfg(not(unix))]
                    {
                        1
                    }
                });
                
                Ok(CommandResult {
                    exit_code,
                    stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                    stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                    #[cfg(feature = "compression")]
                    stdout_compressed: self.compress_output(command, &String::from_utf8_lossy(&output.stdout)),
                    #[cfg(feature = "compression")]
                    stderr_compressed: self.compress_output(command, &String::from_utf8_lossy(&output.stderr)),
                    duration_ms,
                    timed_out: false,
                })
            }
            Err(e) => Err(ExecutorError::Io(e)),
        };

        result
    }

    #[cfg(feature = "compression")]
    fn compress_output(&self, command: &str, output: &str) -> Option<String> {
        self.compressor.compress(command, output, false).map(|r| r.compressed)
    }
}
