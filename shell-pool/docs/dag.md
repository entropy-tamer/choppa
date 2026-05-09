# DAG (Directed Acyclic Graph) Execution

## Overview

DAG execution allows running commands with explicit dependencies, enabling complex workflows where some commands must wait for others to complete before starting. This is implemented with opt-in validation that ensures no cycles exist in the dependency graph.

## Architecture

```mermaid
graph TD
    A[Node A] --> B[Node B]
    A --> C[Node C]
    B --> D[Node D]
    C --> D
    
    style A fill:#e1f5ff
    style B fill:#fff4e1
    style C fill:#fff4e1
    style D fill:#e8f5e9
```

## Topological Sort

The DAG executor uses Kahn's algorithm for topological sorting:

```mermaid
graph LR
    A[Build DAG] --> B[Calculate In-Degrees]
    B --> C[Initialize Queue]
    C --> D[Process Nodes]
    D --> E{All Processed?}
    E -->|Yes| F[Return Order]
    E -->|No| G[Cycle Detected Error]
    
    style A fill:#e1f5ff
    style F fill:#e8f5e9
    style G fill:#ffebee
```

## Usage

### Library Mode

```rust
use shell_pool::{chain::ChainCommand, config::Config, dag::{Dag, DagNode, NodeId}, pool::ProcessPool};

let pool = ProcessPool::from_config(&config);

let mut dag = Dag::new();
let node1 = DagNode::new(
    NodeId::new("node1".to_string()),
    ChainCommand::new("echo".to_string(), vec!["first".to_string()]),
    vec![],
);
let node2 = DagNode::new(
    NodeId::new("node2".to_string()),
    ChainCommand::new("echo".to_string(), vec!["second".to_string()]),
    vec![NodeId::new("node1".to_string())],
);
dag.add_node(node1);
dag.add_node(node2);

let results = pool.execute_dag(dag).await?;
```

### CLI Mode

```bash
shell-pool dag --nodes "echo hello" "" "" "echo world" "" "node0" --timeout 5
```

### JSON-RPC Mode

```json
{
  "jsonrpc": "2.0",
  "method": "execute_dag",
  "params": {
    "nodes": [
      {
        "id": "node1",
        "command": "echo",
        "args": ["first"],
        "dependencies": []
      },
      {
        "id": "node2",
        "command": "echo",
        "args": ["second"],
        "dependencies": ["node1"]
      }
    ],
    "timeout": 5
  },
  "id": 1
}
```

## Implementation Details

### DAG Construction

- Nodes are added with unique IDs
- Dependencies are specified as lists of node IDs
- Edges are automatically managed when nodes are added

### Cycle Detection

- Topological sort is performed before execution
- If not all nodes can be processed, a cycle is detected
- Cycle detection returns an error, preventing infinite loops

### Execution Order

- Commands are executed in topological order
- Dependencies are guaranteed to complete before dependents start
- Results are returned as a vector in execution order

## Error Handling

- Cycles in the dependency graph are detected and rejected
- Missing dependencies result in execution errors
- Command failures propagate to the overall result
- Empty DAGs return empty results

## Performance Considerations

- Topological sort is O(V + E) where V = nodes, E = edges
- Sequential execution respects dependencies
- No parallel execution within the DAG (use `parallel` for independent tasks)
- Suitable for build systems, CI/CD pipelines, and data pipelines

## Use Cases

- Build systems with module dependencies
- CI/CD pipelines with stage dependencies
- Data processing workflows
- Multi-stage deployments
- Task orchestration with prerequisites
