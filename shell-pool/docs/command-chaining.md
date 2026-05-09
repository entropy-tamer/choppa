# Command Chaining

Command chaining allows executing multiple commands sequentially, where each command runs after the previous one completes. This is useful for multi-step operations where the output or exit code of one command may influence subsequent commands.

## Architecture

```mermaid
graph TB
    subgraph "Command Chain Execution"
        A[Chain Request] --> B[Parse Commands]
        B --> C[Command 1]
        C --> D[Command 2]
        D --> E[Command N]
        E --> F[Collect Results]
        F --> G[Return Results]
    end

    style A fill:#e1f5ff
    style C fill:#fff4e1
    style D fill:#fff4e1
    style E fill:#fff4e1
    style G fill:#e1ffe1
```

## Usage

### Library Mode

```rust
use shell_pool::{chain::ChainCommand, config::Config, pool::ProcessPool};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["hello".to_string()]),
        ChainCommand::new("echo".to_string(), vec!["world".to_string()]),
    ];
    
    let results = pool.execute_chain(commands).await?;
    
    for (i, result) in results.iter().enumerate() {
        println!("Command {}: exit_code={}, stdout={}", i, result.exit_code, result.stdout);
    }
    
    pool.shutdown();
    Ok(())
}
```

### CLI Usage

```bash
# Execute multiple commands sequentially
shell-pool chain --commands "echo hello" "echo world"

# With custom timeout
shell-pool chain --commands "echo first" "echo second" --timeout 10
```

### Daemon JSON-RPC

**Request:**
```json
{
  "jsonrpc": "2.0",
  "method": "execute_chain",
  "params": {
    "commands": [
      {"command": "echo", "args": ["hello"]},
      {"command": "echo", "args": ["world"]}
    ],
    "timeout": 5
  },
  "id": 1
}
```

**Response:**
```json
{
  "jsonrpc": "2.0",
  "result": [
    {
      "exit_code": 0,
      "stdout": "hello\n",
      "stderr": "",
      "duration_ms": 5,
      "timed_out": false
    },
    {
      "exit_code": 0,
      "stdout": "world\n",
      "stderr": "",
      "duration_ms": 3,
      "timed_out": false
    }
  ],
  "id": 1
}
```

### Client Library

```rust
use shell_pool::{chain::ChainCommand, ShellPoolClient};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = ShellPoolClient::from_env()?;
    
    let commands = vec![
        ChainCommand::new("echo".to_string(), vec!["hello".to_string()]),
        ChainCommand::new("echo".to_string(), vec!["world".to_string()]),
    ];
    
    let results = client.execute_chain(commands, Some(5)).await?;
    
    for (i, result) in results.iter().enumerate() {
        println!("Command {}: {}", i, result.stdout);
    }
    
    Ok(())
}
```

## Error Handling

If any command in the chain fails, the entire chain execution stops and returns an error. This ensures that dependent commands don't run when prerequisites fail.

## Performance

Command chaining uses the same semaphore-based concurrency control as individual commands. Each command in the chain acquires a permit, executes, and releases the permit before the next command starts. This ensures that the chain doesn't monopolize the pool.

## Use Cases

- Multi-step build processes
- Sequential data processing
- Setup and teardown operations
- Conditional command execution based on previous results
