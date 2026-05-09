use shell_pool::{config::Config, parallel::ParallelCommand, pool::ProcessPool};
use std::time::Duration;

#[tokio::test]
async fn test_parallel_basic() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ParallelCommand::new("echo".to_string(), vec!["hello".to_string()]),
        ParallelCommand::new("echo".to_string(), vec!["world".to_string()]),
    ];
    
    let results = pool.execute_parallel(commands).await.expect("parallel should not fail");
    
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].exit_code, 0);
    assert!(results[0].stdout.contains("hello"));
    assert_eq!(results[1].exit_code, 0);
    assert!(results[1].stdout.contains("world"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_parallel_with_timeout() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ParallelCommand::new("echo".to_string(), vec!["test".to_string()]),
        ParallelCommand::new("echo".to_string(), vec!["timeout".to_string()]),
    ];
    
    let results = pool.execute_parallel_with_timeout(commands, Duration::from_secs(5))
        .await
        .expect("parallel with timeout should not fail");
    
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].exit_code, 0);
    assert_eq!(results[1].exit_code, 0);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_parallel_empty() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands: Vec<ParallelCommand> = vec![];
    
    let results = pool.execute_parallel(commands).await.expect("empty parallel should not fail");
    
    assert_eq!(results.len(), 0);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_parallel_single_command() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ParallelCommand::new("echo".to_string(), vec!["single".to_string()]),
    ];
    
    let results = pool.execute_parallel(commands).await.expect("single command parallel should not fail");
    
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].exit_code, 0);
    assert!(results[0].stdout.contains("single"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_parallel_failure_propagates() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ParallelCommand::new("echo".to_string(), vec!["first".to_string()]),
        ParallelCommand::new("nonexistent_command_12345".to_string(), vec![]),
    ];
    
    let result = pool.execute_parallel(commands).await;
    
    assert!(result.is_err());
    
    pool.shutdown();
}
