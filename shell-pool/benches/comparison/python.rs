use std::process::Command;
use std::time::Duration;

pub struct PythonHarness;

impl PythonHarness {
    pub async fn execute(command: &str, args: &[&str]) -> Result<PythonResult, std::io::Error> {
        let start = std::time::Instant::now();
        let output = Command::new("python3")
            .args(["-c", &format!("import subprocess; subprocess.run(['{}', {}], capture_output=True)", command, args.iter().map(|s| format!("'{}'", s)).collect::<Vec<_>>().join(", "))])
            .output()?;
        let duration = start.elapsed();
        
        Ok(PythonResult {
            exit_code: output.status.code().unwrap_or_else(|| -1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms: duration.as_millis() as u64,
        })
    }
    
    pub async fn execute_with_timeout(command: &str, args: &[&str], timeout: Duration) -> Result<PythonResult, std::io::Error> {
        let start = std::time::Instant::now();
        let output = Command::new("python3")
            .args(["-c", &format!("import subprocess; subprocess.run(['{}', {}], capture_output=True, timeout={})", command, args.iter().map(|s| format!("'{}'", s)).collect::<Vec<_>>().join(", "), timeout.as_secs())])
            .output()?;
        let duration = start.elapsed();
        
        Ok(PythonResult {
            exit_code: output.status.code().unwrap_or_else(|| -1),
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms: duration.as_millis() as u64,
        })
    }
}

pub struct PythonResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}
