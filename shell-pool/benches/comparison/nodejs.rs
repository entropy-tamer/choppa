use std::process::Command;
use std::time::Duration;

pub struct NodeJsHarness;

impl NodeJsHarness {
    pub async fn execute(command: &str, args: &[&str]) -> Result<NodeJsResult, std::io::Error> {
        let start = std::time::Instant::now();
        let output = Command::new("node")
            .args(["-e", &format!("const {spawn} = require('child_process'); {spawn}('{}', {}).on('close', (code) => process.exit(code || 0));", command, args.iter().map(|s| format!("'{}'", s)).collect::<Vec<_>>().join(", "))])
            .output()?;
        let duration = start.elapsed();
        
        Ok(NodeJsResult {
            exit_code: output.status.code().unwrap_or_else(|| -1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms: duration.as_millis() as u64,
        })
    }
    
    pub async fn execute_with_timeout(command: &str, args: &[&str], _timeout: Duration) -> Result<NodeJsResult, std::io::Error> {
        let start = std::time::Instant::now();
        let output = Command::new("node")
            .args(["-e", &format!("const {spawn} = require('child_process'); const child = {spawn}('{}', {}); setTimeout(() => child.kill(), {}); child.on('close', (code) => process.exit(code || 0));", command, args.iter().map(|s| format!("'{}'", s)).collect::<Vec<_>>().join(", "), _timeout.as_millis())])
            .output()?;
        let duration = start.elapsed();
        
        Ok(NodeJsResult {
            exit_code: output.status.code().unwrap_or_else(|| -1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms: duration.as_millis() as u64,
        })
    }
}

pub struct NodeJsResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}
