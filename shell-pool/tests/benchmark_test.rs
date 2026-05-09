use shell_pool::{config::Config, pool::ProcessPool};
use std::time::Duration;

#[tokio::test]
async fn test_harness_basic_execution() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let result = pool.execute("echo", &["test"]).await.expect("test should not fail");
    
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("test"));
    
    pool.shutdown();
}

#[tokio::test]
async fn test_harness_timeout() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let result = pool.execute_with_timeout("sleep", &["10"], Duration::from_millis(100)).await.expect("test should not fail");
    
    assert!(result.timed_out);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_harness_concurrent_execution() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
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
    
    pool.shutdown();
}
