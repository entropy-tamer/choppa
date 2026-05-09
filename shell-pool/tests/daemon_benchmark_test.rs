use shell_pool::client::ShellPoolClient;
use std::path::PathBuf;
use std::time::Instant;
use std::process::Command;

#[tokio::test]
async fn benchmark_daemon_vs_bash_sequential_10() {
    let socket_path = PathBuf::from("/run/user/1000/shell-pool.sock");
    let mut client = ShellPoolClient::new(socket_path.clone());
    
    // Warmup
    for _ in 0..3 {
        let _ = client.execute("echo", &["warmup"], Some(5), None, None).await;
    }
    
    // Benchmark daemon
    let start = Instant::now();
    for i in 0..10 {
        let _ = client.execute("echo", &[&i.to_string()], Some(5), None, None).await;
    }
    let daemon_time = start.elapsed();
    
    // Benchmark bash -c
    let start = Instant::now();
    for i in 0..10 {
        let output = Command::new("bash")
            .arg("-c")
            .arg(&format!("echo {}", i))
            .output()
            .expect("bash command failed");
    }
    let bash_time = start.elapsed();
    
    println!("Daemon sequential 10: {:?}", daemon_time);
    println!("Bash -c sequential 10: {:?}", bash_time);
    println!("Speedup: {:.2}x", bash_time.as_secs_f64() / daemon_time.as_secs_f64());
}

#[tokio::test]
async fn benchmark_daemon_vs_bash_sequential_50() {
    let socket_path = PathBuf::from("/run/user/1000/shell-pool.sock");
    let mut client = ShellPoolClient::new(socket_path.clone());
    
    // Warmup
    for _ in 0..3 {
        let _ = client.execute("echo", &["warmup"], Some(5), None, None).await;
    }
    
    // Benchmark daemon
    let start = Instant::now();
    for i in 0..50 {
        let _ = client.execute("echo", &[&i.to_string()], Some(5), None, None).await;
    }
    let daemon_time = start.elapsed();
    
    // Benchmark bash -c
    let start = Instant::now();
    for i in 0..50 {
        let output = Command::new("bash")
            .arg("-c")
            .arg(&format!("echo {}", i))
            .output()
            .expect("bash command failed");
    }
    let bash_time = start.elapsed();
    
    println!("Daemon sequential 50: {:?}", daemon_time);
    println!("Bash -c sequential 50: {:?}", bash_time);
    println!("Speedup: {:.2}x", bash_time.as_secs_f64() / daemon_time.as_secs_f64());
}

#[tokio::test]
async fn benchmark_daemon_vs_bash_sequential_100() {
    let socket_path = PathBuf::from("/run/user/1000/shell-pool.sock");
    let mut client = ShellPoolClient::new(socket_path.clone());
    
    // Warmup
    for _ in 0..3 {
        let _ = client.execute("echo", &["warmup"], Some(5), None, None).await;
    }
    
    // Benchmark daemon
    let start = Instant::now();
    for i in 0..100 {
        let _ = client.execute("echo", &[&i.to_string()], Some(5), None, None).await;
    }
    let daemon_time = start.elapsed();
    
    // Benchmark bash -c
    let start = Instant::now();
    for i in 0..100 {
        let output = Command::new("bash")
            .arg("-c")
            .arg(&format!("echo {}", i))
            .output()
            .expect("bash command failed");
    }
    let bash_time = start.elapsed();
    
    println!("Daemon sequential 100: {:?}", daemon_time);
    println!("Bash -c sequential 100: {:?}", bash_time);
    println!("Speedup: {:.2}x", bash_time.as_secs_f64() / daemon_time.as_secs_f64());
}

#[tokio::test]
async fn benchmark_daemon_concurrent_10() {
    let socket_path = PathBuf::from("/run/user/1000/shell-pool.sock");
    let mut handles = vec![];
    
    // Warmup
    let mut client = ShellPoolClient::new(socket_path.clone());
    for _ in 0..3 {
        let _ = client.execute("echo", &["warmup"], Some(5), None, None).await;
    }
    
    // Benchmark concurrent daemon
    let start = Instant::now();
    for _i in 0..10 {
        let socket_path = socket_path.clone();
        let handle = tokio::spawn(async move {
            let mut client = ShellPoolClient::new(socket_path);
            let _ = client.execute("echo", &["test"], Some(5), None, None).await;
        });
        handles.push(handle);
    }
    
    for handle in handles {
        handle.await.expect("task failed");
    }
    let daemon_time = start.elapsed();
    
    // Benchmark concurrent bash -c
    let start = Instant::now();
    let mut bash_handles = vec![];
    for _ in 0..10 {
        let handle = std::thread::spawn(|| {
            let _ = Command::new("bash")
                .arg("-c")
                .arg("echo test")
                .output()
                .expect("bash command failed");
        });
        bash_handles.push(handle);
    }
    
    for handle in bash_handles {
        handle.join().expect("thread failed");
    }
    let bash_time = start.elapsed();
    
    println!("Daemon concurrent 10: {:?}", daemon_time);
    println!("Bash -c concurrent 10: {:?}", bash_time);
    println!("Speedup: {:.2}x", bash_time.as_secs_f64() / daemon_time.as_secs_f64());
}

#[tokio::test]
async fn benchmark_daemon_session_overhead() {
    let socket_path = PathBuf::from("/run/user/1000/shell-pool.sock");
    let mut client = ShellPoolClient::new(socket_path.clone());
    
    // Benchmark without session
    let start = Instant::now();
    for i in 0..50 {
        let _ = client.execute("echo", &[&i.to_string()], Some(5), None, None).await;
    }
    let no_session_time = start.elapsed();
    
    // Benchmark with session
    let session_id = client.session_create("benchmark_session", None).await.expect("operation should succeed");
    
    let start = Instant::now();
    for i in 0..50 {
        let _ = client.execute("echo", &[&i.to_string()], Some(5), None, Some(&session_id)).await;
    }
    let with_session_time = start.elapsed();
    
    let _ = client.session_destroy(&session_id).await;
    
    println!("No session 50: {:?}", no_session_time);
    println!("With session 50: {:?}", with_session_time);
    println!("Session overhead: {:.2}x", with_session_time.as_secs_f64() / no_session_time.as_secs_f64());
}
