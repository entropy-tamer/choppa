# Pipeline Execution

## Overview

Pipeline execution allows chaining multiple commands with Unix pipe semantics, where the stdout of one command is connected to the stdin of the next. This enables powerful data processing workflows similar to bash pipelines like `echo "hello" | cat`.

## Architecture

```mermaid
graph LR
    A[Command 1] -->|stdout| B[Pipe]
    B -->|stdin| C[Command 2]
    C -->|stdout| D[Pipe]
    D -->|stdin| E[Command N]
    E -->|stdout| F[Final Output]
    
    style A fill:#e1f5ff
    style C fill:#e1f5ff
    style E fill:#e1f5ff
    style B fill:#fff4e1
    style D fill:#fff4e1
    style F fill:#e8f5e9
```

## Usage

### Library Mode

```rust
use shell_pool::{chain::ChainCommand, pool::ProcessPool};

let pool = ProcessPool::from_config(&config);

let commands = vec![
    ChainCommand::new("echo".to_string(), vec!["hello".to_string()]),
    ChainCommand::new("cat".to_string(), vec![]),
];

let result = pool.execute_pipeline(commands).await?;
println!("Output: {}", result.stdout);
```

### CLI Mode

```bash
shell-pool pipeline --commands echo hello cat --timeout 5
```

### JSON-RPC Mode

```json
{
  "jsonrpc": "2.0",
  "method": "execute_pipeline",
  "params": {
    "commands": [
      {"command": "echo", "args": ["hello"]},
      {"command": "cat", "args": []}
    ],
    "timeout": 5
  },
  "id": 1
}
```

## Implementation Details

The pipeline implementation uses shell interpretation to achieve true Unix pipe semantics:

1. Commands are joined with `|` operators
2. The combined command is executed via `sh -c`
3. Arguments are properly quoted using `shlex` to handle special characters
4. Stdout/stderr are captured from the final command in the pipeline

This approach ensures that shell features like pipes, redirections, and shell operators work correctly.

## Error Handling

- If any command in the pipeline fails, the pipeline returns a non-zero exit code
- Empty pipelines return an error
- Timeout is applied to the entire pipeline execution

## Performance Considerations

- Pipeline execution has minimal overhead compared to bash
- The shell interpretation adds slight overhead but ensures correct pipe semantics
- For simple command chaining without pipes, consider using `chain` instead

## Use Cases

- Log processing: `cat log.txt | grep error | wc -l`
- Data transformation: `echo "data" | sed 's/data/result/'`
- Command composition: Building complex workflows from simple commands
