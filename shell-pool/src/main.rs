use clap::{Parser, Subcommand};
use shell_pool::{chain::ChainCommand, config::Config, daemon::Daemon, dag::Dag, parallel::ParallelCommand, pool::ProcessPool};
use std::time::Duration;
use tracing_subscriber::{EnvFilter, fmt};

#[derive(Parser)]
#[command(name = "shell-pool")]
#[command(about = "Rust application shell command pool for process execution", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Execute a command through the pool
    Exec {
        #[arg(short, long)]
        command: String,
        #[arg(short, long)]
        args: Vec<String>,
        #[arg(short, long)]
        timeout: Option<u64>,
        #[arg(last = true)]
        trailing_args: Vec<String>,
    },
    /// Show pool statistics
    Stats,
    /// Run as a daemon with persistent process pool
    Daemon {
        #[arg(short, long)]
        socket_path: Option<String>,
        #[arg(short, long)]
        json_rpc: bool,
    },
    /// Execute a chain of commands sequentially
    Chain {
        #[arg(short, long, id = "command")]
        command: Vec<String>,
        #[arg(short, long)]
        timeout: Option<u64>,
    },
    /// Execute a pipeline of commands with Unix pipe semantics
    Pipeline {
        #[arg(short, long, id = "command")]
        command: Vec<String>,
        #[arg(short, long)]
        timeout: Option<u64>,
    },
    /// Execute commands in parallel
    Parallel {
        #[arg(short, long, id = "command")]
        command: Vec<String>,
        #[arg(short, long)]
        timeout: Option<u64>,
    },
    /// Execute a DAG of commands with dependencies
    Dag {
        #[arg(short, long, id = "node", value_name = "CMD")]
        nodes: Vec<String>,
        #[arg(short, long)]
        timeout: Option<u64>,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env();
    
    if config.debug {
        let filter = EnvFilter::from_default_env()
            .add_directive(tracing::Level::DEBUG.into());
        fmt().with_env_filter(filter).init();
    } else {
        let filter = EnvFilter::from_default_env()
            .add_directive(tracing::Level::INFO.into());
        fmt().with_env_filter(filter).init();
    }
    
    let cli = Cli::parse();
    
    match cli.command {
        Commands::Exec { command, args, timeout, trailing_args } => {
            let pool = ProcessPool::from_config(&config);
            
            let timeout_ms = timeout.unwrap_or(config.pool.command_timeout.as_secs());
            let timeout = Duration::from_secs(timeout_ms);
            
            let mut all_args = args;
            all_args.extend(trailing_args);
            let args_ref: Vec<&str> = all_args.iter().map(std::string::String::as_str).collect();
            
            let result = pool.execute_with_timeout(&command, &args_ref, timeout).await?;
            
            println!("Exit code: {}", result.exit_code);
            println!("Duration: {}ms", result.duration_ms);
            println!("Timed out: {}", result.timed_out);
            
            if !result.stdout.is_empty() {
                println!("\n=== STDOUT ===");
                println!("{}", result.stdout);
            }
            
            if !result.stderr.is_empty() {
                println!("\n=== STDERR ===");
                println!("{}", result.stderr);
            }
            
            pool.shutdown();
        }
        Commands::Stats => {
            let pool = ProcessPool::from_config(&config);
            let stats = pool.stats();
            
            println!("Pool Statistics:");
            println!("  Total: {}", stats.total);
            println!("  Active: {}", stats.active);
            println!("  Idle: {}", stats.idle);
            
            pool.shutdown();
        }
        Commands::Daemon { socket_path, json_rpc } => {
            let daemon = Daemon::new(config, socket_path, json_rpc);
            daemon.run().await.map_err(|e| format!("Daemon error: {}", e))?;
        }
        Commands::Chain { command, timeout } => {
            let pool = ProcessPool::from_config(&config);
            
            let timeout_ms = timeout.unwrap_or(config.pool.command_timeout.as_secs());
            let timeout = Duration::from_secs(timeout_ms);
            
            let chain_commands: Vec<ChainCommand> = command
                .iter()
                .map(|cmd_str| {
                    let parts: Vec<&str> = cmd_str.splitn(2, ' ').collect();
                    let cmd = parts[0].to_string();
                    let args: Vec<String> = if parts.len() > 1 {
                        parts[1].split_whitespace().map(|s: &str| s.to_string()).collect()
                    } else {
                        vec![]
                    };
                    ChainCommand::new(cmd, args)
                })
                .collect();
            
            let results = pool.execute_chain_with_timeout(chain_commands, timeout).await?;
            
            for (i, result) in results.iter().enumerate() {
                println!("Command {}:", i + 1);
                println!("  Exit code: {}", result.exit_code);
                println!("  Duration: {}ms", result.duration_ms);
                println!("  Timed out: {}", result.timed_out);
                
                if !result.stdout.is_empty() {
                    println!("  STDOUT: {}", result.stdout.trim());
                }
                
                if !result.stderr.is_empty() {
                    println!("  STDERR: {}", result.stderr.trim());
                }
                println!();
            }
            
            pool.shutdown();
        }
        Commands::Pipeline { command, timeout } => {
            let pool = ProcessPool::from_config(&config);
            
            let timeout_ms = timeout.unwrap_or(config.pool.command_timeout.as_secs());
            let timeout = Duration::from_secs(timeout_ms);
            
            let pipeline_commands: Vec<ChainCommand> = command
                .iter()
                .map(|cmd_str| {
                    let parts: Vec<&str> = cmd_str.splitn(2, ' ').collect();
                    let cmd = parts[0].to_string();
                    let args: Vec<String> = if parts.len() > 1 {
                        parts[1].split_whitespace().map(|s: &str| s.to_string()).collect()
                    } else {
                        vec![]
                    };
                    ChainCommand::new(cmd, args)
                })
                .collect();
            
            let result = pool.execute_pipeline_with_timeout(pipeline_commands, timeout).await?;
            
            println!("Exit code: {}", result.exit_code);
            println!("Duration: {}ms", result.duration_ms);
            println!("Timed out: {}", result.timed_out);
            
            if !result.stdout.is_empty() {
                println!("STDOUT: {}", result.stdout.trim());
            }
            
            if !result.stderr.is_empty() {
                println!("STDERR: {}", result.stderr.trim());
            }
            
            pool.shutdown();
        }
        Commands::Parallel { command, timeout } => {
            let pool = ProcessPool::from_config(&config);
            
            let timeout_ms = timeout.unwrap_or(config.pool.command_timeout.as_secs());
            let timeout = Duration::from_secs(timeout_ms);
            
            let parallel_commands: Vec<ParallelCommand> = command
                .iter()
                .map(|cmd_str| {
                    let parts: Vec<&str> = cmd_str.splitn(2, ' ').collect();
                    let cmd = parts[0].to_string();
                    let args: Vec<String> = if parts.len() > 1 {
                        parts[1].split_whitespace().map(|s: &str| s.to_string()).collect()
                    } else {
                        vec![]
                    };
                    ParallelCommand::new(cmd, args)
                })
                .collect();
            
            let results = pool.execute_parallel_with_timeout(parallel_commands, timeout).await?;
            
            for (i, result) in results.iter().enumerate() {
                println!("Command {}:", i + 1);
                println!("  Exit code: {}", result.exit_code);
                println!("  Duration: {}ms", result.duration_ms);
                println!("  Timed out: {}", result.timed_out);
                
                if !result.stdout.is_empty() {
                    println!("  STDOUT: {}", result.stdout.trim());
                }
                
                if !result.stderr.is_empty() {
                    println!("  STDERR: {}", result.stderr.trim());
                }
                println!();
            }
            
            pool.shutdown();
        }
        Commands::Dag { nodes, timeout } => {
            use shell_pool::dag::{DagNode, NodeId};
            
            let pool = ProcessPool::from_config(&config);
            
            let timeout_ms = timeout.unwrap_or(config.pool.command_timeout.as_secs());
            let timeout = Duration::from_secs(timeout_ms);
            
            let mut dag = Dag::new();
            for (i, cmd_str) in nodes.iter().enumerate() {
                let parts: Vec<&str> = cmd_str.splitn(2, ' ').collect();
                let cmd = parts[0].to_string();
                let args: Vec<String> = if parts.len() > 1 {
                    parts[1].split_whitespace().map(|s: &str| s.to_string()).collect()
                } else {
                    vec![]
                };
                let dag_node = DagNode::new(
                    NodeId::new(format!("node_{}", i)),
                    ChainCommand::new(cmd, args),
                    vec![],
                );
                dag.add_node(dag_node);
            }
            
            let results = pool.execute_dag_with_timeout(dag, timeout).await?;
            
            for (i, result) in results.iter().enumerate() {
                println!("Node {}:", i + 1);
                println!("  Exit code: {}", result.exit_code);
                println!("  Duration: {}ms", result.duration_ms);
                println!("  Timed out: {}", result.timed_out);
                
                if !result.stdout.is_empty() {
                    println!("  STDOUT: {}", result.stdout.trim());
                }
                
                if !result.stderr.is_empty() {
                    println!("  STDERR: {}", result.stderr.trim());
                }
                println!();
            }
            
            pool.shutdown();
        }
    }
    
    Ok(())
}
