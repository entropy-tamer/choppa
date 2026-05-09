use crate::{config::Config, pool::ProcessPool, executor::{CommandResult, ExecutorError}};
use std::time::Duration;

pub struct BenchmarkHarness {
    pub pool: ProcessPool,
}

impl BenchmarkHarness {
    #[must_use]
    pub fn new(pool_size: usize) -> Self {
        let mut config = Config::default();
        config.pool.pool_size = pool_size;
        config.pool.command_timeout = Duration::from_secs(10);
        
        Self {
            pool: ProcessPool::from_config(&config),
        }
    }
    
    /// Executes a command through the pool.
    /// 
    /// # Errors
    /// Returns an error if the command execution fails or times out.
    pub async fn execute(&self, command: &str, args: &[&str]) -> Result<CommandResult, ExecutorError> {
        self.pool.execute(command, args).await
    }
    
    /// Executes a command through the pool with a timeout.
    /// 
    /// # Errors
    /// Returns an error if the command execution fails or times out.
    pub async fn execute_with_timeout(&self, command: &str, args: &[&str], timeout: Duration) -> Result<CommandResult, ExecutorError> {
        self.pool.execute_with_timeout(command, args, timeout).await
    }
    
    pub fn shutdown(self) {
        self.pool.shutdown();
    }
}
