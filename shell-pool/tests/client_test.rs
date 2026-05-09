use shell_pool::client::ShellPoolClient;
use tempfile::TempDir;
use tokio::time::sleep;
use std::time::Duration;
use shell_pool::{config::Config, daemon::Daemon};

#[tokio::test]
async fn test_client_execute() {
    let temp_dir = TempDir::new().expect("operation should succeed");
    let socket_path = temp_dir.path().join("test.sock");
    
    let config = Config {
        pool: shell_pool::config::PoolConfig {
            pool_size: 2,
            idle_timeout: Duration::from_secs(60),
            command_timeout: Duration::from_secs(2),
            socket_path: None,
        },
        debug: false,
    };
    
    let daemon = Daemon::new(config, Some(socket_path.to_str().expect("operation should succeed").to_string()), true);
    
    // Start daemon in background
    tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Create client and execute command
    let mut client = ShellPoolClient::new(socket_path.clone());
    
    let result = client.execute("echo", &["hello"], Some(5), None, None).await.expect("operation should succeed");
    
    assert_eq!(result.exit_code, 0);
    assert!(result.stdout.contains("hello"));
}

#[tokio::test]
async fn test_client_stats() {
    let temp_dir = TempDir::new().expect("operation should succeed");
    let socket_path = temp_dir.path().join("test.sock");
    
    let config = Config {
        pool: shell_pool::config::PoolConfig {
            pool_size: 5,
            idle_timeout: Duration::from_secs(60),
            command_timeout: Duration::from_secs(2),
            socket_path: None,
        },
        debug: false,
    };
    
    let daemon = Daemon::new(config, Some(socket_path.to_str().expect("operation should succeed").to_string()), true);
    
    // Start daemon in background
    tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Create client and get stats
    let mut client = ShellPoolClient::new(socket_path.clone());
    
    let stats = client.stats().await.expect("operation should succeed");
    
    assert_eq!(stats.total, 5);
}

#[tokio::test]
async fn test_client_ping() {
    let temp_dir = TempDir::new().expect("operation should succeed");
    let socket_path = temp_dir.path().join("test.sock");
    
    let config = Config {
        pool: shell_pool::config::PoolConfig {
            pool_size: 2,
            idle_timeout: Duration::from_secs(60),
            command_timeout: Duration::from_secs(2),
            socket_path: None,
        },
        debug: false,
    };
    
    let daemon = Daemon::new(config, Some(socket_path.to_str().expect("operation should succeed").to_string()), true);
    
    // Start daemon in background
    tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Create client and ping
    let mut client = ShellPoolClient::new(socket_path.clone());
    
    let pong = client.ping().await.expect("operation should succeed");
    
    assert!(pong);
}
