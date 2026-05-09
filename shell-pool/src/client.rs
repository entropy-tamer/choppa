use crate::chain::ChainCommand;
use crate::dag::Dag;
use crate::parallel::ParallelCommand;
use serde::{Deserialize, Serialize};
use serde_json;
use std::path::PathBuf;

#[cfg(feature = "tokio-runtime")]
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[cfg(feature = "tokio-runtime")]
use tokio::net::UnixStream;

#[cfg(feature = "smol-runtime")]
use futures_lite::{AsyncReadExt, AsyncWriteExt};

#[cfg(feature = "smol-runtime")]
use async_net::unix::UnixStream;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRequest {
    pub jsonrpc: String,
    pub method: String,
    pub params: serde_json::Value,
    pub id: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonResponse {
    pub jsonrpc: String,
    pub result: serde_json::Value,
    pub id: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecuteParams {
    pub command: String,
    pub args: Vec<String>,
    pub timeout: Option<u64>,
    pub working_dir: Option<String>,
    pub session_id: Option<String>,
    pub workflow_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChainCommandParams {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecuteChainParams {
    pub commands: Vec<ChainCommandParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecutePipelineParams {
    pub commands: Vec<ChainCommandParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParallelCommandParams {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecuteParallelParams {
    pub commands: Vec<ParallelCommandParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DagNodeParams {
    pub id: String,
    pub command: String,
    pub args: Vec<String>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecuteDagParams {
    pub nodes: Vec<DagNodeParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionCreateParams {
    pub name: String,
    pub env_vars: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommandResult {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
    pub timed_out: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PoolStats {
    pub active: usize,
    pub idle: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
    pub env_vars: std::collections::HashMap<String, String>,
    pub created_at: u64,
}

pub struct ShellPoolClient {
    socket_path: PathBuf,
    next_id: u64,
}

impl ShellPoolClient {
    pub fn new(socket_path: PathBuf) -> Self {
        Self {
            socket_path,
            next_id: 1,
        }
    }
    
    pub fn from_env() -> Result<Self, String> {
        let socket_path = std::env::var("SHELL_POOL_SOCKET_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                if let Ok(uid) = std::env::var("UID") {
                    PathBuf::from(format!("/run/user/{}/shell-pool.sock", uid))
                } else {
                    PathBuf::from("/tmp/shell-pool.sock")
                }
            });
        
        Ok(Self::new(socket_path))
    }
    
    async fn send_request(&mut self, request: JsonRequest) -> Result<JsonResponse, String> {
        let mut stream = UnixStream::connect(&self.socket_path)
            .await
            .map_err(|e| format!("Failed to connect to socket: {}", e))?;
        
        let request_json = serde_json::to_string(&request)
            .map_err(|e| format!("Failed to serialize request: {}", e))?;
        
        stream.write_all(request_json.as_bytes())
            .await
            .map_err(|e| format!("Failed to write request: {}", e))?;
        
        let mut buffer = [0u8; 8192];
        let n = stream.read(&mut buffer)
            .await
            .map_err(|e| format!("Failed to read response: {}", e))?;
        
        let response: JsonResponse = serde_json::from_slice(&buffer[..n])
            .map_err(|e| format!("Failed to deserialize response: {}", e))?;
        
        Ok(response)
    }
    
    pub async fn execute(
        &mut self,
        command: &str,
        args: &[&str],
        timeout: Option<u64>,
        working_dir: Option<&str>,
        session_id: Option<&str>,
    ) -> Result<CommandResult, String> {
        let params = ExecuteParams {
            command: command.to_string(),
            args: args.iter().map(|s| s.to_string()).collect(),
            timeout,
            working_dir: working_dir.map(|s| s.to_string()),
            session_id: session_id.map(|s| s.to_string()),
            workflow_id: None,
        };
        
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "execute".to_string(),
            params: serde_json::to_value(params)
                .map_err(|e| format!("Failed to serialize params: {}", e))?,
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let result: CommandResult = serde_json::from_value(response.result)
            .map_err(|e| format!("Failed to deserialize result: {}", e))?;
        
        Ok(result)
    }
    
    pub async fn stats(&mut self) -> Result<PoolStats, String> {
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "stats".to_string(),
            params: serde_json::json!({}),
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let stats: PoolStats = serde_json::from_value(response.result)
            .map_err(|e| format!("Failed to deserialize stats: {}", e))?;
        
        Ok(stats)
    }
    
    pub async fn ping(&mut self) -> Result<bool, String> {
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "ping".to_string(),
            params: serde_json::json!({}),
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        Ok(response.result.get("status").and_then(|v| v.as_str()) == Some("ok"))
    }
    
    pub async fn session_create(
        &mut self,
        name: &str,
        env_vars: Option<std::collections::HashMap<String, String>>,
    ) -> Result<String, String> {
        let params = SessionCreateParams {
            name: name.to_string(),
            env_vars,
        };
        
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "session_create".to_string(),
            params: serde_json::to_value(params)
                .map_err(|e| format!("Failed to serialize params: {}", e))?,
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let session_id = response.result.get("session_id")
            .and_then(|v| v.as_str())
            .ok_or("Missing session_id in response")?
            .to_string();
        
        Ok(session_id)
    }
    
    pub async fn session_list(&mut self) -> Result<Vec<SessionInfo>, String> {
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "session_list".to_string(),
            params: serde_json::json!({}),
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let sessions: Vec<SessionInfo> = serde_json::from_value(response.result)
            .map_err(|e| format!("Failed to deserialize sessions: {}", e))?;
        
        Ok(sessions)
    }
    
    pub async fn session_destroy(&mut self, session_id: &str) -> Result<bool, String> {
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "session_destroy".to_string(),
            params: serde_json::json!({"session_id": session_id}),
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let destroyed = response.result.get("destroyed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        
        Ok(destroyed)
    }
    
    pub async fn execute_chain(
        &mut self,
        commands: Vec<ChainCommand>,
        timeout: Option<u64>,
    ) -> Result<Vec<CommandResult>, String> {
        let chain_params: Vec<ChainCommandParams> = commands.into_iter()
            .map(|cmd| ChainCommandParams {
                command: cmd.command,
                args: cmd.args,
            })
            .collect();
        
        let params = ExecuteChainParams {
            commands: chain_params,
            timeout,
        };
        
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "execute_chain".to_string(),
            params: serde_json::to_value(params)
                .map_err(|e| format!("Failed to serialize params: {}", e))?,
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let results: Vec<CommandResult> = serde_json::from_value(response.result)
            .map_err(|e| format!("Failed to deserialize results: {}", e))?;
        
        Ok(results)
    }
    
    pub async fn execute_pipeline(
        &mut self,
        commands: Vec<ChainCommand>,
        timeout: Option<u64>,
    ) -> Result<CommandResult, String> {
        let pipeline_params: Vec<ChainCommandParams> = commands.into_iter()
            .map(|cmd| ChainCommandParams {
                command: cmd.command,
                args: cmd.args,
            })
            .collect();
        
        let params = ExecutePipelineParams {
            commands: pipeline_params,
            timeout,
        };
        
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "execute_pipeline".to_string(),
            params: serde_json::to_value(params)
                .map_err(|e| format!("Failed to serialize params: {}", e))?,
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let result: CommandResult = serde_json::from_value(response.result)
            .map_err(|e| format!("Failed to deserialize result: {}", e))?;
        
        Ok(result)
    }
    
    pub async fn execute_parallel(
        &mut self,
        commands: Vec<ParallelCommand>,
        timeout: Option<u64>,
    ) -> Result<Vec<CommandResult>, String> {
        let parallel_params: Vec<ParallelCommandParams> = commands.into_iter()
            .map(|cmd| ParallelCommandParams {
                command: cmd.command,
                args: cmd.args,
            })
            .collect();
        
        let params = ExecuteParallelParams {
            commands: parallel_params,
            timeout,
        };
        
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "execute_parallel".to_string(),
            params: serde_json::to_value(params)
                .map_err(|e| format!("Failed to serialize params: {}", e))?,
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let results: Vec<CommandResult> = serde_json::from_value(response.result)
            .map_err(|e| format!("Failed to deserialize results: {}", e))?;
        
        Ok(results)
    }
    
    pub async fn execute_dag(
        &mut self,
        dag: Dag,
        timeout: Option<u64>,
    ) -> Result<Vec<CommandResult>, String> {
        let nodes = dag.nodes().values()
            .map(|node| {
                let dependencies = node.dependencies.iter().map(|d| d.as_str().to_string()).collect();
                DagNodeParams {
                    id: node.id.as_str().to_string(),
                    command: node.command.command.clone(),
                    args: node.command.args.clone(),
                    dependencies,
                }
            })
            .collect();
        
        let params = ExecuteDagParams {
            nodes,
            timeout,
        };
        
        let request = JsonRequest {
            jsonrpc: "2.0".to_string(),
            method: "execute_dag".to_string(),
            params: serde_json::to_value(params)
                .map_err(|e| format!("Failed to serialize params: {}", e))?,
            id: self.next_id,
        };
        
        self.next_id += 1;
        
        let response = self.send_request(request).await?;
        
        let results: Vec<CommandResult> = serde_json::from_value(response.result)
            .map_err(|e| format!("Failed to deserialize results: {}", e))?;
        
        Ok(results)
    }
}
