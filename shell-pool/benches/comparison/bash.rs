use std::process::Command;
use std::time::Duration;

pub struct BashHarness;

impl BashHarness {
    pub async fn execute(command: &str, args: &[&str]) -> Result<BashResult, std::io::Error> {
        let start = std::time::Instant::now();
        let output = Command::new("bash")
            .args(["-c", &format!("{} {}", command, args.join(" "))])
            .output()?;
        let duration = start.elapsed();
        
        Ok(BashResult {
            exit_code: output.status.code().unwrap_or_else(|| -1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms: duration.as_millis() as u64,
        })
    }
    
    pub async fn execute_with_timeout(command: &str, args: &[&str], _timeout: Duration) -> Result<BashResult, std::io::Error> {
        // Bash doesn't have built-in timeout, use external timeout command
        let start = std::time::Instant::now();
        let output = Command::new("timeout")
            .args([_timeout.as_secs().to_string().as_str(), "bash", "-c", &format!("{} {}", command, args.join(" "))])
            .output()?;
        let duration = start.elapsed();
        
        Ok(BashResult {
            exit_code: output.status.code().unwrap_or_else(|| -1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms: duration.as_millis() as u64,
        })
    }
}

pub struct BashResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}
