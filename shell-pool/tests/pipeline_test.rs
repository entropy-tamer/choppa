use shell_pool::{chain::ChainCommand, config::Config, pool::ProcessPool};
use std::time::Duration;

#[tokio::test]
async fn test_pipeline_basic() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["hello".to_string()]),
        ChainCommand::new("cat".to_string(), vec![]),
    ];
    
    let result = pool.execute_pipeline(commands).await.expect("pipeline should not fail");
    
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("hello"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_pipeline_with_timeout() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["test".to_string()]),
        ChainCommand::new("cat".to_string(), vec![]),
    ];
    
    let result = pool.execute_pipeline_with_timeout(commands, Duration::from_secs(5))
        .await
        .expect("pipeline with timeout should not fail");
    
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("test"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_pipeline_empty() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands: Vec<ChainCommand> = vec![];
    
    let result = pool.execute_pipeline(commands).await;
    
    assert!(result.is_err());
    
    pool.shutdown();
}

#[tokio::test]
async fn test_pipeline_single_command() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["single".to_string()]),
    ];
    
    let result = pool.execute_pipeline(commands).await.expect("single command pipeline should not fail");
    
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("single"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_pipeline_failure_propagates() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["first".to_string()]),
        ChainCommand::new("nonexistent_command_12345".to_string(), vec![]),
    ];
    
    let result = pool.execute_pipeline(commands).await.expect("pipeline should complete");
    
    assert_ne!(result.exit_code, 0, "pipeline should have non-zero exit code on failure");
    
    pool.shutdown();
}
