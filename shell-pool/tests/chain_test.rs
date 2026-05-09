use shell_pool::{chain::ChainCommand, config::Config, pool::ProcessPool};
use std::time::Duration;

#[tokio::test]
async fn test_chain_basic() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["hello".to_string()]),
        ChainCommand::new("echo".to_string(), vec!["world".to_string()]),
    ];
    
    let results = pool.execute_chain(commands).await.expect("chain should not fail");
    
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].exit_code, 0);
    assert!(results[0].stdout.contains("hello"));
    assert_eq!(results[1].exit_code, 0);
    assert!(results[1].stdout.contains("world"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_chain_with_timeout() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["test".to_string()]),
        ChainCommand::new("echo".to_string(), vec!["timeout".to_string()]),
    ];
    
    let results = pool.execute_chain_with_timeout(commands, Duration::from_secs(5))
        .await
        .expect("chain with timeout should not fail");
    
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].exit_code, 0);
    assert_eq!(results[1].exit_code, 0);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_chain_empty() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands: Vec<ChainCommand> = vec![];
    
    let results = pool.execute_chain(commands).await.expect("empty chain should not fail");
    
    assert_eq!(results.len(), 0);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_chain_single_command() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["single".to_string()]),
    ];
    
    let results = pool.execute_chain(commands).await.expect("single command chain should not fail");
    
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].exit_code, 0);
    assert!(results[0].stdout.contains("single"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_chain_failure_propagates() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["first".to_string()]),
        ChainCommand::new("nonexistent_command_12345".to_string(), vec![]),
    ];
    
    let result = pool.execute_chain(commands).await;
    
    assert!(result.is_err());
    
    pool.shutdown();
}
