use crate::chain::ChainCommand;
use crate::config::Config;
use crate::dag::Dag;
use crate::parallel::ParallelCommand;
use crate::pool::ProcessPool;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{error, info};

#[cfg(feature = "tokio-runtime")]
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[cfg(feature = "tokio-runtime")]
use tokio::net::UnixStream;

#[cfg(feature = "tokio-runtime")]
use tokio::net::UnixListener;

#[cfg(feature = "tokio-runtime")]
use tokio::signal;

// Note: async-signal not available in vendor, signal handling disabled for smol runtime
// #[cfg(feature = "smol-runtime")]
// use async_signal;

#[cfg(feature = "tokio-runtime")]
use tokio::sync::RwLock;

// Note: daemon is disabled for smol runtime due to tokio-specific signal handling
// #[cfg(feature = "smol-runtime")]
// use futures_lite::{AsyncReadExt, AsyncWriteExt};
// #[cfg(feature = "smol-runtime")]
// use async_net::unix::UnixListener;
// #[cfg(feature = "smol-runtime")]
// use async_net::unix::UnixStream;
// #[cfg(feature = "smol-runtime")]
// use async_lock::RwLock;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteParams {
    pub command: String,
    pub args: Vec<String>,
    pub timeout: Option<u64>,
    pub working_dir: Option<String>,
    pub session_id: Option<String>,
    pub workflow_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChainCommandParams {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteChainParams {
    pub commands: Vec<ChainCommandParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutePipelineParams {
    pub commands: Vec<ChainCommandParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParallelCommandParams {
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteParallelParams {
    pub commands: Vec<ParallelCommandParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DagNodeParams {
    pub id: String,
    pub command: String,
    pub args: Vec<String>,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecuteDagParams {
    pub nodes: Vec<DagNodeParams>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionCreateParams {
    pub name: String,
    pub env_vars: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub name: String,
    pub env_vars: HashMap<String, String>,
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub id: String,
    pub name: String,
    pub env_vars: HashMap<String, String>,
    pub created_at: u64,
}

#[derive(Debug, Clone)]
pub struct SessionManager {
    sessions: Arc<RwLock<HashMap<String, Session>>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
        }
    }
    
    pub async fn create(&self, name: String, env_vars: Option<HashMap<String, String>>) -> String {
        let id = format!("session_{}", uuid::Uuid::new_v4().to_string());
        let session = Session {
            id: id.clone(),
            name,
            env_vars: env_vars.unwrap_or_default(),
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("operation should succeed")
                .as_secs(),
        };
        
        let mut sessions = self.sessions.write().await;
        sessions.insert(id.clone(), session);
        id
    }
    
    pub async fn list(&self) -> Vec<SessionInfo> {
        let sessions = self.sessions.read().await;
        sessions.values().map(|s| SessionInfo {
            id: s.id.clone(),
            name: s.name.clone(),
            env_vars: s.env_vars.clone(),
            created_at: s.created_at,
        }).collect()
    }
    
    pub async fn destroy(&self, id: &str) -> bool {
        let mut sessions = self.sessions.write().await;
        sessions.remove(id).is_some()
    }
    
    pub async fn get(&self, id: &str) -> Option<Session> {
        let sessions = self.sessions.read().await;
        sessions.get(id).cloned()
    }
}

pub struct Daemon {
    config: Config,
    socket_path: PathBuf,
    use_json_rpc: bool,
    pool: Arc<ProcessPool>,
    session_manager: SessionManager,
}

impl Daemon {
    pub fn new(config: Config, socket_path: Option<String>, use_json_rpc: bool) -> Self {
        let socket_path = socket_path
            .map(PathBuf::from)
            .unwrap_or_else(|| Self::default_socket_path());
        
        let pool = Arc::new(ProcessPool::from_config(&config));
        let session_manager = SessionManager::new();
        
        Self {
            config,
            socket_path,
            use_json_rpc,
            pool,
            session_manager,
        }
    }
    
    fn default_socket_path() -> PathBuf {
        if let Ok(uid) = std::env::var("UID") {
            PathBuf::from(format!("/run/user/{}/shell-pool.sock", uid))
        } else {
            PathBuf::from("/tmp/shell-pool.sock")
        }
    }
    
    pub async fn run(&self) -> Result<(), String> {
        info!("Starting shell-pool daemon on {}", self.socket_path.display());
        
        // Remove existing socket if present
        if self.socket_path.exists() {
            std::fs::remove_file(&self.socket_path)
                .map_err(|e| format!("Failed to remove socket: {}", e))?;
        }
        
        // Create parent directory if needed
        if let Some(parent) = self.socket_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory: {}", e))?;
        }
        
        let listener = UnixListener::bind(&self.socket_path)
            .map_err(|e| format!("Failed to bind socket: {}", e))?;
        info!("Daemon listening on {}", self.socket_path.display());
        
        // Set up signal handlers
        let ctrl_c = signal::ctrl_c();
        let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())
            .map_err(|e| format!("Failed to set up signal handler: {}", e))?;
        
        tokio::select! {
            _ = self.accept_connections(listener) => {
                info!("Connection acceptor stopped");
            }
            _ = ctrl_c => {
                info!("Received Ctrl+C, shutting down");
            }
            _ = terminate.recv() => {
                info!("Received SIGTERM, shutting down");
            }
        }
        
        // Cleanup socket
        if self.socket_path.exists() {
            std::fs::remove_file(&self.socket_path)
                .map_err(|e| format!("Failed to remove socket: {}", e))?;
            info!("Removed socket {}", self.socket_path.display());
        }
        
        self.pool.shutdown();
        info!("Daemon shutdown complete");
        
        Ok(())
    }
    
    async fn accept_connections(&self, listener: UnixListener) -> Result<(), String> {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    let pool = self.pool.clone();
                    let session_manager = self.session_manager.clone();
                    let use_json_rpc = self.use_json_rpc;
                    tokio::spawn(async move {
                        if let Err(e) = Self::handle_connection(stream, pool, session_manager, use_json_rpc).await {
                            error!("Connection error: {}", e);
                        }
                    });
                }
                Err(e) => {
                    error!("Accept error: {}", e);
                    break;
                }
            }
        }
        Ok(())
    }
    
    async fn handle_connection(
        mut stream: UnixStream,
        pool: Arc<ProcessPool>,
        session_manager: SessionManager,
        use_json_rpc: bool,
    ) -> Result<(), String> {
        let mut buffer = [0u8; 8192];
        
        loop {
            match stream.read(&mut buffer).await {
                Ok(0) => {
                    // Connection closed
                    break;
                }
                Ok(n) => {
                    let data = &buffer[..n];
                    
                    if use_json_rpc {
                        match Self::handle_json_rpc(data, &pool, &session_manager).await {
                            Ok(response) => {
                                let _ = stream.write_all(response.as_bytes()).await;
                            }
                            Err(e) => {
                                error!("JSON-RPC error: {}", e);
                            }
                        }
                    } else {
                        // Simple protocol: just execute command
                        match Self::handle_simple_protocol(data, &pool).await {
                            Ok(response) => {
                                let _ = stream.write_all(response.as_bytes()).await;
                            }
                            Err(e) => {
                                error!("Protocol error: {}", e);
                            }
                        }
                    }
                }
                Err(e) => {
                    error!("Read error: {}", e);
                    break;
                }
            }
        }
        
        Ok(())
    }
    
    async fn handle_json_rpc(data: &[u8], pool: &Arc<ProcessPool>, session_manager: &SessionManager) -> Result<String, String> {
        let request: JsonRequest = serde_json::from_slice(data)
            .map_err(|e| format!("Failed to parse JSON-RPC request: {}", e))?;
        
        let result = match request.method.as_str() {
            "execute" => {
                let params: ExecuteParams = serde_json::from_value(request.params)
                    .map_err(|e| format!("Failed to parse execute params: {}", e))?;
                let timeout = std::time::Duration::from_secs(params.timeout.unwrap_or(5));
                
                let args_ref: Vec<&str> = params.args.iter().map(|s| s.as_str()).collect();
                let result = pool.execute_with_timeout(&params.command, &args_ref, timeout).await
                    .map_err(|e| format!("Command execution failed: {}", e))?;
                
                serde_json::to_value(result)
                    .map_err(|e| format!("Failed to serialize result: {}", e))?
            }
            "stats" => {
                let stats = pool.stats();
                serde_json::to_value(stats)
                    .map_err(|e| format!("Failed to serialize stats: {}", e))?
            }
            "ping" => {
                serde_json::json!({"status": "ok"})
            }
            "session_create" => {
                let params: SessionCreateParams = serde_json::from_value(request.params)
                    .map_err(|e| format!("Failed to parse session_create params: {}", e))?;
                let session_id = session_manager.create(params.name, params.env_vars).await;
                serde_json::json!({"session_id": session_id})
            }
            "session_list" => {
                let sessions = session_manager.list().await;
                serde_json::to_value(sessions)
                    .map_err(|e| format!("Failed to serialize sessions: {}", e))?
            }
            "session_destroy" => {
                let params: serde_json::Value = request.params;
                let session_id = params.get("session_id")
                    .and_then(|v| v.as_str())
                    .ok_or("Missing session_id parameter")?;
                let destroyed = session_manager.destroy(session_id).await;
                serde_json::json!({"destroyed": destroyed})
            }
            "execute_chain" => {
                let params: ExecuteChainParams = serde_json::from_value(request.params)
                    .map_err(|e| format!("Failed to parse execute_chain params: {}", e))?;
                
                let commands: Vec<ChainCommand> = params.commands.into_iter()
                    .map(|cmd| ChainCommand::new(cmd.command, cmd.args))
                    .collect();
                
                let timeout = std::time::Duration::from_secs(params.timeout.unwrap_or(5));
                
                let results = pool.execute_chain_with_timeout(commands, timeout).await
                    .map_err(|e| format!("Chain execution failed: {}", e))?;
                
                serde_json::to_value(results)
                    .map_err(|e| format!("Failed to serialize results: {}", e))?
            }
            "execute_pipeline" => {
                let params: ExecutePipelineParams = serde_json::from_value(request.params)
                    .map_err(|e| format!("Failed to parse execute_pipeline params: {}", e))?;
                
                let commands: Vec<ChainCommand> = params.commands.into_iter()
                    .map(|cmd| ChainCommand::new(cmd.command, cmd.args))
                    .collect();
                
                let timeout = std::time::Duration::from_secs(params.timeout.unwrap_or(5));
                
                let result = pool.execute_pipeline_with_timeout(commands, timeout).await
                    .map_err(|e| format!("Pipeline execution failed: {}", e))?;
                
                serde_json::to_value(result)
                    .map_err(|e| format!("Failed to serialize result: {}", e))?
            }
            "execute_parallel" => {
                let params: ExecuteParallelParams = serde_json::from_value(request.params)
                    .map_err(|e| format!("Failed to parse execute_parallel params: {}", e))?;
                
                let commands: Vec<ParallelCommand> = params.commands.into_iter()
                    .map(|cmd| ParallelCommand::new(cmd.command, cmd.args))
                    .collect();
                
                let timeout = std::time::Duration::from_secs(params.timeout.unwrap_or(5));
                
                let results = pool.execute_parallel_with_timeout(commands, timeout).await
                    .map_err(|e| format!("Parallel execution failed: {}", e))?;
                
                serde_json::to_value(results)
                    .map_err(|e| format!("Failed to serialize results: {}", e))?
            }
            "execute_dag" => {
                let params: ExecuteDagParams = serde_json::from_value(request.params)
                    .map_err(|e| format!("Failed to parse execute_dag params: {}", e))?;
                
                use crate::dag::{DagNode, NodeId};
                use crate::chain::ChainCommand;
                
                let mut dag = Dag::new();
                for node_param in params.nodes {
                    let node_id = NodeId::new(node_param.id.clone());
                    let command = ChainCommand::new(node_param.command, node_param.args);
                    let dependencies: Vec<NodeId> = node_param.dependencies
                        .iter()
                        .map(|d| NodeId::new(d.clone()))
                        .collect();
                    let node = DagNode::new(node_id, command, dependencies);
                    dag.add_node(node);
                }
                
                let timeout = std::time::Duration::from_secs(params.timeout.unwrap_or(5));
                
                let results = pool.execute_dag_with_timeout(dag, timeout).await
                    .map_err(|e| format!("DAG execution failed: {}", e))?;
                
                serde_json::to_value(results)
                    .map_err(|e| format!("Failed to serialize results: {}", e))?
            }
            _ => {
                serde_json::json!({"error": "Unknown method"})
            }
        };
        
        let response = JsonResponse {
            jsonrpc: "2.0".to_string(),
            result,
            id: request.id,
        };
        
        serde_json::to_string(&response)
            .map_err(|e| format!("Failed to serialize response: {}", e))
    }
    
    async fn handle_simple_protocol(data: &[u8], pool: &Arc<ProcessPool>) -> Result<String, String> {
        let command = std::str::from_utf8(data)
            .map_err(|e| format!("Failed to parse command: {}", e))?
            .trim();
        let parts: Vec<&str> = command.split_whitespace().collect();
        
        if parts.is_empty() {
            return Ok("Error: Empty command\n".to_string());
        }
        
        let cmd = parts[0];
        let args = &parts[1..];
        let timeout = std::time::Duration::from_secs(5);
        
        let result = pool.execute_with_timeout(cmd, args, timeout).await
            .map_err(|e| format!("Command execution failed: {}", e))?;
        
        let output = format!(
            "Exit code: {}\nDuration: {}ms\nTimed out: {}\n\n=== STDOUT ===\n{}\n\n=== STDERR ===\n{}\n",
            result.exit_code,
            result.duration_ms,
            result.timed_out,
            result.stdout,
            result.stderr
        );
        
        Ok(output)
    }
}
