use shell_pool::{config::Config, executor::CommandExecutor, pool::ProcessPool};
use std::time::Duration;

#[tokio::test]
async fn test_executor_basic() {
    let executor = CommandExecutor::new(Duration::from_secs(2));
    let result = executor.execute("echo", &["test"]).await.expect("test should not fail");
    
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("test"));
    assert!(!result.timed_out);
}

#[tokio::test]
async fn test_executor_timeout() {
    let executor = CommandExecutor::new(Duration::from_millis(100));
    let result = executor.execute("sleep", &["10"]).await.expect("test should not fail");
    
    assert!(result.timed_out);
    assert_eq!(result.exit_code, -1);
}

#[tokio::test]
async fn test_pool_basic() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let result = pool.execute("echo", &["test"]).await.expect("test should not fail");
    
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("test"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_pool_stats() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let stats = pool.stats();
    assert_eq!(stats.total, 10);
    assert_eq!(stats.active, 0);
    assert_eq!(stats.idle, 10);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_pool_concurrent() {
    let config = Config::default();
    
    let mut handles = vec![];
    
    for i in 0..5 {
        let pool = ProcessPool::from_config(&config);
        let i_str = i.to_string();
        let handle = tokio::spawn(async move {
            let result = pool.execute("echo", &[&i_str]).await.expect("test should not fail");
            result.stdout.trim().to_string()
        });
        handles.push(handle);
    }
    
    let mut results = vec![];
    for handle in handles {
        results.push(handle.await.expect("test should not fail"));
    }
    
    assert_eq!(results.len(), 5);
}

#[tokio::test]
async fn test_config_from_env() {
    unsafe {
        std::env::set_var("SHELL_POOL_SIZE", "5");
        std::env::set_var("SHELL_POOL_COMMAND_TIMEOUT", "1");
        std::env::set_var("AGENT_HOOKS_DEBUG", "true");
    }
    
    let config = Config::from_env();
    
    assert_eq!(config.pool.pool_size, 5);
    assert_eq!(config.pool.command_timeout, Duration::from_secs(1));
    assert!(config.debug);
    
    unsafe {
        std::env::remove_var("SHELL_POOL_SIZE");
        std::env::remove_var("SHELL_POOL_COMMAND_TIMEOUT");
        std::env::remove_var("AGENT_HOOKS_DEBUG");
    }
}
