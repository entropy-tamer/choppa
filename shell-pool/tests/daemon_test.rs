use shell_pool::{config::Config, daemon::Daemon};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::time::sleep;

#[tokio::test]
async fn test_session_create() {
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
    let daemon_handle = tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Connect and create session
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "session_create",
        "params": {
            "name": "test_session",
            "env_vars": {
                "TEST_VAR": "test_value"
            }
        },
        "id": 1
    });
    
    stream.write_all(request.to_string().as_bytes()).await.expect("operation should succeed");
    
    let mut buffer = [0u8; 8192];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response: serde_json::Value = serde_json::from_slice(&buffer[..n]).expect("operation should succeed");
    
    assert_eq!(response["jsonrpc"], "2.0");
    assert!(response["result"]["session_id"].is_string());
    assert!(response["result"]["session_id"].as_str().expect("operation should succeed").starts_with("session_"));
    
    stream.shutdown().await.expect("operation should succeed");
}

#[tokio::test]
async fn test_session_list() {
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
    let daemon_handle = tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Create a session first
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "session_create",
        "params": {
            "name": "test_session"
        },
        "id": 1
    });
    
    stream.write_all(request.to_string().as_bytes()).await.expect("operation should succeed");
    let mut buffer = [0u8; 8192];
    stream.read(&mut buffer).await.expect("operation should succeed");
    stream.shutdown().await.expect("operation should succeed");
    
    // List sessions
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "session_list",
        "params": {},
        "id": 2
    });
    
    stream.write_all(request.to_string().as_bytes()).await.expect("operation should succeed");
    
    let mut buffer = [0u8; 8192];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response: serde_json::Value = serde_json::from_slice(&buffer[..n]).expect("operation should succeed");
    
    assert_eq!(response["jsonrpc"], "2.0");
    assert!(response["result"].is_array());
    assert_eq!(response["result"].as_array().expect("operation should succeed").len(), 1);
    
    stream.shutdown().await.expect("operation should succeed");
}

#[tokio::test]
async fn test_session_destroy() {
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
    let daemon_handle = tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Create a session first
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "session_create",
        "params": {
            "name": "test_session"
        },
        "id": 1
    });
    
    stream.write_all(request.to_string().as_bytes()).await.expect("operation should succeed");
    let mut buffer = [0u8; 8192];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response: serde_json::Value = serde_json::from_slice(&buffer[..n]).expect("operation should succeed");
    let session_id = response["result"]["session_id"].as_str().expect("operation should succeed").to_string();
    stream.shutdown().await.expect("operation should succeed");
    
    // Destroy the session
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = serde_json::json!({
        "jsonrpc": "2.0",
        "method": "session_destroy",
        "params": {
            "session_id": session_id
        },
        "id": 2
    });
    
    stream.write_all(request.to_string().as_bytes()).await.expect("operation should succeed");
    
    let mut buffer = [0u8; 8192];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response: serde_json::Value = serde_json::from_slice(&buffer[..n]).expect("operation should succeed");
    
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["result"]["destroyed"], true);
    
    stream.shutdown().await.expect("operation should succeed");
}

#[tokio::test]
async fn test_daemon_basic_execution() {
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
    
    let daemon = Daemon::new(
        config,
        Some(socket_path.to_string_lossy().to_string()),
        false,
    );
    
    // Start daemon in background
    let daemon_handle = tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Connect and send simple command
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    stream.write_all(b"echo test\n").await.expect("operation should succeed");
    
    let mut buffer = [0u8; 1024];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response = String::from_utf8_lossy(&buffer[..n]);
    
    assert!(response.contains("Exit code: 0"));
    assert!(response.contains("test"));
    
    // Shutdown daemon
    stream.shutdown().await.expect("operation should succeed");
    daemon_handle.abort();
}

#[tokio::test]
async fn test_daemon_json_rpc_execute() {
    let temp_dir = TempDir::new().expect("operation should succeed");
    let socket_path = temp_dir.path().join("test-rpc.sock");
    
    let config = Config {
        pool: shell_pool::config::PoolConfig {
            pool_size: 2,
            idle_timeout: Duration::from_secs(60),
            command_timeout: Duration::from_secs(2),
            socket_path: None,
        },
        debug: false,
    };
    
    let daemon = Daemon::new(
        config,
        Some(socket_path.to_string_lossy().to_string()),
        true,
    );
    
    // Start daemon in background
    let daemon_handle = tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Connect and send JSON-RPC request
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = r#"{"jsonrpc":"2.0","method":"execute","params":{"command":"echo","args":["hello"],"timeout":5},"id":1}"#;
    stream.write_all(request.as_bytes()).await.expect("operation should succeed");
    
    let mut buffer = [0u8; 1024];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response = String::from_utf8_lossy(&buffer[..n]);
    
    assert!(response.contains("jsonrpc"));
    assert!(response.contains("result"));
    assert!(response.contains("exit_code"));
    
    // Shutdown daemon
    stream.shutdown().await.expect("operation should succeed");
    daemon_handle.abort();
}

#[tokio::test]
async fn test_daemon_json_rpc_stats() {
    let temp_dir = TempDir::new().expect("operation should succeed");
    let socket_path = temp_dir.path().join("test-stats.sock");
    
    let config = Config {
        pool: shell_pool::config::PoolConfig {
            pool_size: 5,
            idle_timeout: Duration::from_secs(60),
            command_timeout: Duration::from_secs(2),
            socket_path: None,
        },
        debug: false,
    };
    
    let daemon = Daemon::new(
        config,
        Some(socket_path.to_string_lossy().to_string()),
        true,
    );
    
    // Start daemon in background
    let daemon_handle = tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Connect and send stats request
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = r#"{"jsonrpc":"2.0","method":"stats","params":{},"id":2}"#;
    stream.write_all(request.as_bytes()).await.expect("operation should succeed");
    
    let mut buffer = [0u8; 1024];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response = String::from_utf8_lossy(&buffer[..n]);
    
    assert!(response.contains("total"));
    assert!(response.contains("active"));
    assert!(response.contains("idle"));
    
    // Shutdown daemon
    stream.shutdown().await.expect("operation should succeed");
    daemon_handle.abort();
}

#[tokio::test]
async fn test_daemon_json_rpc_ping() {
    let temp_dir = TempDir::new().expect("operation should succeed");
    let socket_path = temp_dir.path().join("test-ping.sock");
    
    let config = Config {
        pool: shell_pool::config::PoolConfig {
            pool_size: 2,
            idle_timeout: Duration::from_secs(60),
            command_timeout: Duration::from_secs(2),
            socket_path: None,
        },
        debug: false,
    };
    
    let daemon = Daemon::new(
        config,
        Some(socket_path.to_string_lossy().to_string()),
        true,
    );
    
    // Start daemon in background
    let daemon_handle = tokio::spawn(async move {
        let _: Result<(), String> = daemon.run().await;
    });
    
    // Wait for daemon to start
    sleep(Duration::from_millis(100)).await;
    
    // Connect and send ping request
    let mut stream = UnixStream::connect(&socket_path).await.expect("operation should succeed");
    
    let request = r#"{"jsonrpc":"2.0","method":"ping","params":{},"id":3}"#;
    stream.write_all(request.as_bytes()).await.expect("operation should succeed");
    
    let mut buffer = [0u8; 1024];
    let n = stream.read(&mut buffer).await.expect("operation should succeed");
    let response = String::from_utf8_lossy(&buffer[..n]);
    
    assert!(response.contains("status"));
    assert!(response.contains("ok"));
    
    // Shutdown daemon
    stream.shutdown().await.expect("operation should succeed");
    daemon_handle.abort();
}
