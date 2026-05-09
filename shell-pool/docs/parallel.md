# Parallel Execution

## Overview

Parallel execution allows running multiple commands concurrently, which is useful for independent tasks that can run simultaneously without dependencies.

## Architecture

```mermaid
graph TB
    A[ProcessPool] --> B[Command 1]
    A --> C[Command 2]
    A --> D[Command 3]
    A --> E[Command N]
    
    B --> F[Result 1]
    C --> G[Result 2]
    D --> H[Result 3]
    E --> I[Result N]
    
    F --> J[Collect Results]
    G --> J
    H --> J
    I --> J
    
    style A fill:#e1f5ff
    style B fill:#fff4e1
    style C fill:#fff4e1
    style D fill:#fff4e1
    style E fill:#fff4e1
    style J fill:#e8f5e9
```

## Usage

### Library Mode

```rust
use shell_pool::{parallel::ParallelCommand, pool::ProcessPool};

let pool = ProcessPool::from_config(&config);

let commands = vec![
    ParallelCommand::new("echo".to_string(), vec!["hello".to_string()]),
    ParallelCommand::new("echo".to_string(), vec!["world".to_string()]),
];

let results = pool.execute_parallel(commands).await?;
for (i, result) in results.iter().enumerate() {
    println!("Command {}: {}", i + 1, result.stdout.trim());
}
```

### CLI Mode

```bash
shell-pool parallel --commands echo hello echo world --timeout 5
```

### JSON-RPC Mode

```json
{
  "jsonrpc": "2.0",
  "method": "execute_parallel",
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

## Implementation Details

Parallel execution uses tokio's async task spawning:

1. Each command is spawned as a separate async task
2. Tasks run concurrently using tokio's scheduler
3. Results are collected in order of task completion
4. All tasks must complete before returning results

## Error Handling

- If any command fails, the parallel execution returns an error
- Empty command lists return empty results
- Timeout applies to the entire parallel execution

## Performance Considerations

- Parallel execution can significantly speed up independent tasks
- Limited by the ProcessPool's semaphore size
- Each command uses a separate process, so be mindful of resource usage

## Use Cases

- Running independent tests in parallel
- Processing multiple files simultaneously
- Executing health checks across multiple services
- Batch operations where order doesn't matter
