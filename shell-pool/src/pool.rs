use crate::chain::{ChainCommand, Pipeline};
use crate::config::PoolConfig;
use crate::dag::{Dag, DagExecutor};
use crate::executor::{CommandExecutor, CommandResult, ExecutorError};
use crate::parallel::{ParallelCommand, ParallelExecution};
use std::sync::Arc;
use std::time::Duration;
use tracing::info;

#[cfg(feature = "tokio-runtime")]
use tokio::sync::Semaphore;

#[cfg(feature = "smol-runtime")]
use async_lock::Semaphore;

#[derive(Debug, Clone, serde::Serialize)]
pub struct PoolStats {
    pub active: usize,
    pub idle: usize,
    pub total: usize,
}

pub struct ProcessPool {
    config: PoolConfig,
    executor: CommandExecutor,
    semaphore: Arc<Semaphore>,
    active_count: Arc<std::sync::atomic::AtomicUsize>,
}

impl ProcessPool {
    #[must_use]
    pub fn new(config: PoolConfig) -> Self {
        let executor = CommandExecutor::new(config.command_timeout);
        let semaphore = Arc::new(Semaphore::new(config.pool_size));
        let active_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        
        Self {
            config,
            executor,
            semaphore,
            active_count,
        }
    }
    
    #[must_use]
    pub fn from_config(config: &crate::config::Config) -> Self {
        Self::new(config.pool.clone())
    }
    
    /// Executes a command through the pool.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if the command execution fails or times out.
    pub async fn execute(&self, command: &str, args: &[&str]) -> Result<CommandResult, ExecutorError> {
        #[cfg(feature = "tokio-runtime")]
        let permit = self.semaphore.acquire().await.expect("Semaphore closed");
        
        #[cfg(feature = "smol-runtime")]
        let permit = self.semaphore.acquire().await;
        
        self.active_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        
        let result = self.executor.execute(command, args).await;
        
        self.active_count.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        
        drop(permit);
        result
    }
    
    /// Executes a command through the pool with a timeout.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if the command execution fails or times out.
    pub async fn execute_with_timeout(
        &self,
        command: &str,
        args: &[&str],
        timeout: Duration,
    ) -> Result<CommandResult, ExecutorError> {
        #[cfg(feature = "tokio-runtime")]
        let permit = self.semaphore.acquire().await.expect("Semaphore closed");
        
        #[cfg(feature = "smol-runtime")]
        let permit = self.semaphore.acquire().await;
        
        self.active_count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        
        let result = self.executor.execute_with_timeout(command, args, timeout).await;
        
        self.active_count.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        
        drop(permit);
        result
    }
    
    #[must_use]
    pub fn stats(&self) -> PoolStats {
        let active = self.active_count.load(std::sync::atomic::Ordering::Relaxed);
        let total = self.config.pool_size;
        let idle = total.saturating_sub(active);
        
        PoolStats { active, idle, total }
    }
    
    pub fn shutdown(&self) {
        info!("Shutting down process pool");
        // Semaphore will be dropped when all permits are released
    }

    /// Executes a chain of commands sequentially.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if any command execution fails.
    pub async fn execute_chain(&self, commands: Vec<ChainCommand>) -> Result<Vec<CommandResult>, ExecutorError> {
        let mut results = Vec::new();
        
        for cmd in commands {
            let args: Vec<&str> = cmd.args.iter().map(|s| s.as_str()).collect();
            let result = self.execute(&cmd.command, &args).await?;
            results.push(result);
        }
        
        Ok(results)
    }
    
    /// Executes a chain of commands sequentially with a timeout.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if any command execution fails or times out.
    pub async fn execute_chain_with_timeout(
        &self,
        commands: Vec<ChainCommand>,
        timeout: Duration,
    ) -> Result<Vec<CommandResult>, ExecutorError> {
        let mut results = Vec::new();
        
        for cmd in commands {
            let args: Vec<&str> = cmd.args.iter().map(|s| s.as_str()).collect();
            let result = self.execute_with_timeout(&cmd.command, &args, timeout).await?;
            results.push(result);
        }
        
        Ok(results)
    }
    
    /// Executes a pipeline of commands with Unix pipe semantics.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if pipeline execution fails.
    pub async fn execute_pipeline(&self, commands: Vec<ChainCommand>) -> Result<CommandResult, ExecutorError> {
        let mut pipeline = Pipeline::new(self.executor.clone());
        for cmd in commands {
            pipeline = pipeline.add_command(cmd.command, cmd.args);
        }
        
        pipeline.execute().await
    }
    
    /// Executes a pipeline of commands with Unix pipe semantics and timeout.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if pipeline execution fails or times out.
    pub async fn execute_pipeline_with_timeout(
        &self,
        commands: Vec<ChainCommand>,
        timeout: Duration,
    ) -> Result<CommandResult, ExecutorError> {
        let mut pipeline = Pipeline::new(self.executor.clone());
        for cmd in commands {
            pipeline = pipeline.add_command(cmd.command, cmd.args);
        }
        
        tokio::time::timeout(timeout, pipeline.execute())
            .await
            .map_err(|_| ExecutorError::Timeout(timeout))?
    }
    
    /// Executes a DAG of commands with opt-in validation.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if DAG validation fails or execution fails.
    pub async fn execute_dag(&self, dag: Dag) -> Result<Vec<CommandResult>, ExecutorError> {
        let executor = DagExecutor::new(self.executor.clone());
        let results = executor.execute(&dag).await?;
        let results_vec: Vec<CommandResult> = results.into_values().collect();
        Ok(results_vec)
    }
    
    /// Executes a DAG of commands with opt-in validation and timeout.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if DAG validation fails or execution fails or times out.
    pub async fn execute_dag_with_timeout(
        &self,
        dag: Dag,
        timeout: Duration,
    ) -> Result<Vec<CommandResult>, ExecutorError> {
        tokio::time::timeout(timeout, self.execute_dag(dag))
            .await
            .map_err(|_| ExecutorError::Timeout(timeout))?
    }
    
    /// Executes commands in parallel.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if any command execution fails.
    pub async fn execute_parallel(&self, commands: Vec<ParallelCommand>) -> Result<Vec<CommandResult>, ExecutorError> {
        let mut parallel = ParallelExecution::new();
        for cmd in commands {
            parallel = parallel.add_command(cmd.command, cmd.args);
        }
        
        parallel.execute().await
    }
    
    /// Executes commands in parallel with a timeout.
    /// 
    /// # Panics
    /// Panics if the semaphore has been closed, which should never happen in normal operation.
    /// 
    /// # Errors
    /// Returns an error if any command execution fails or times out.
    pub async fn execute_parallel_with_timeout(
        &self,
        commands: Vec<ParallelCommand>,
        timeout: Duration,
    ) -> Result<Vec<CommandResult>, ExecutorError> {
        let mut parallel = ParallelExecution::new().with_timeout(timeout);
        for cmd in commands {
            parallel = parallel.add_command(cmd.command, cmd.args);
        }
        
        parallel.execute().await
    }
}
