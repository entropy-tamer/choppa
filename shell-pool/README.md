# 🦊 Shell Pool

![Hero Image](https://git.sly.so/reynard/shell-pool/media/branch/main/assets/shell-pool-hero.webp)

A Rust application for bash shell command execution using a process pool. This tool maintains a pool of pre-warmed shells for command execution with timeout protection and concurrent execution support.

## What This Tool Does

This tool provides a process pool for bash shell command execution. Instead of spawning a new shell process for each command, the pool reuses existing shell processes. This approach reduces the overhead of process initialization.

The tool includes timeout protection to prevent commands from hanging indefinitely. Commands that exceed their timeout are terminated and the timeout is reported in the result.

Concurrent execution is controlled through a semaphore. The semaphore limits the number of commands that can run simultaneously, preventing the system from becoming overwhelmed.

The tool provides statistics about pool usage, including the number of active and idle processes. These statistics help monitor the pool's behavior and adjust configuration.

Execution is designed to avoid common issues with shell subprocess management. The tool does not source .bashrc files, does not use named pipes, and does not allow indefinite blocking.

## Installation

Install via cargo:
```bash
cd tools/shell-pool
cargo install --path . --force
```

Binary location: `~/.cargo/bin/shell-pool`

If `~/.cargo/bin` is not in your PATH, add to `~/.bashrc`:
```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

## Architecture Overview

```mermaid
graph TB
    subgraph "Shell Pool Architecture"
        CLI[CLI Interface<br/>clap]
        Config[Configuration<br/>Environment Variables]
        Pool[Process Pool<br/>Semaphore-based]
        Executor[Command Executor<br/>tokio::process]
    end

    subgraph "Core Components"
        Stats[Pool Statistics]
        Timeout[Timeout Protection]
        Concurrent[Concurrent Execution]
    end

    CLI --> Config
    Config --> Pool
    Pool --> Executor
    Pool --> Stats
    Executor --> Timeout
    Pool --> Concurrent

    style CLI fill:#e1f5ff
    style Pool fill:#fff4e1
    style Executor fill:#ffe1f5
```

## Core Concepts

### Process Pool

The process pool maintains a fixed number of execution slots using a semaphore. Commands wait for available permits, ensuring controlled concurrency without overwhelming the system.

```mermaid
graph LR
    A[Command Request] -->|acquire permit| B[Semaphore]
    B -->|permit available| C[Execute Command]
    B -->|no permit| D[Wait Queue]
    D -->|permit released| C
    C -->|release permit| B
    C --> E[Return Result]

    style B fill:#e1ffe1
    style C fill:#fff4e1
    style E fill:#e1f5ff
```

**Notation:**
- Semaphore: Controls concurrent execution with fixed pool size
- Permit: Token representing one execution slot
- Wait queue: Commands waiting for available permits

**Features:**
- Configurable pool size (default: 10)
- Semaphore-based concurrency control
- Atomic permit acquisition/release
- Pool statistics (active, idle, total)

### Command Execution

Commands are executed using tokio's async process spawning with configurable timeouts.

```mermaid
graph LR
    A[Command] -->|spawn| B[tokio::process::Command]
    B -->|output| C[Async Output]
    C -->|timeout| D[tokio::time::timeout]
    D -->|success| E[Parse Output]
    D -->|timeout| F[Timeout Result]
    E --> G[CommandResult]
    F --> G

    style B fill:#e1f5ff
    style D fill:#fff4e1
    style G fill:#e1ffe1
```

**Notation:**
- tokio::process::Command: Async process spawning
- tokio::time::timeout: Timeout wrapper for async operations
- CommandResult: Structured result with exit code, stdout, stderr, duration

**Features:**
- Direct process spawning (no shell wrapper)
- Configurable timeout (default: 2s)
- Stdout/stderr capture
- Exit code and signal handling
- Timed out flag for detection

### Timeout Protection

Hard timeouts prevent commands from hanging indefinitely.

```mermaid
graph TB
    subgraph "Timeout Flow"
        Start[Start Command] -->|set timeout| Timer[Timer Start]
        Timer --> Execute[Execute Async]
        Execute -->|complete| Success[Return Result]
        Execute -->|timeout| Timeout[Timeout Triggered]
        Timeout --> Kill[Kill Process]
        Kill --> TimeoutResult[Return Timeout Result]
    end

    style Success fill:#e1ffe1
    style Timeout fill:#ffe1e1
    style TimeoutResult fill:#fff4e1
```

**Features:**
- Per-command timeout configuration
- Process termination on timeout
- Timeout flag in result
- Graceful degradation

## Quick Start

### Basic Command Execution

```bash
shell-pool exec --command echo --args "hello world"
```

Output:
```
Exit code: 0
Duration: 13ms
Timed out: false

=== STDOUT ===
hello world
```

### Commands with Dash Arguments

Use `--` to separate shell-pool arguments from command arguments:

```bash
shell-pool exec --command ls -- -la "/tmp"
shell-pool exec --command journalctl -- -n "8" --no-pager
```

### Pool Statistics

```bash
shell-pool stats
```

Output:
```
Pool Statistics:
  Total: 10
  Active: 0
  Idle: 10
```

### Benchmark Performance

Shell-pool includes a benchmark suite using Criterion.rs to measure performance characteristics. The benchmarks compare shell-pool against traditional shell calling methods.

Run all benchmarks:
```bash
cargo bench
```

Run specific benchmark suites:
```bash
cargo bench --bench concurrency  # Concurrency control benchmarks
cargo bench --bench timeout       # Timeout protection benchmarks
cargo bench --bench queueing       # Ordered queueing benchmarks
cargo bench --bench safety         # Safety feature benchmarks
cargo bench --bench resource       # Resource usage benchmarks
cargo bench --bench comparison_bash      # Bash comparison
cargo bench --bench comparison_python    # Python comparison
cargo bench --bench comparison_nodejs    # Node.js comparison
```

#### Shell-Pool Performance

The following table shows shell-pool performance across different scenarios:

| Benchmark | Configuration | Average Time |
|-----------|--------------|-------------|
| Concurrency | pool_2_commands_10 | 7.67ms |
| Concurrency | pool_2_commands_50 | 42.06ms |
| Concurrency | pool_2_commands_100 | 78.54ms |
| Concurrency | pool_10_commands_10 | 6.89ms |
| Concurrency | pool_10_commands_50 | 37.62ms |
| Concurrency | pool_10_commands_100 | 68.85ms |
| Concurrency | pool_30_commands_10 | 7.00ms |
| Concurrency | pool_30_commands_50 | 35.35ms |
| Concurrency | pool_30_commands_100 | 78.11ms |
| Queueing | sequential_10 | 15.28ms |
| Queueing | sequential_50 | 76.70ms |
| Queueing | sequential_100 | 167.38ms |
| Resource | sustained_100 | 158.25ms |
| Resource | sustained_500 | 787.40ms |
| Resource | sustained_1000 | 1.63s |
| Safety | safe_execution | 1.47ms |
| Timeout | timeout_100ms | 102.71ms |
| Timeout | timeout_500ms | 503.26ms |
| Timeout | timeout_1000ms | 1.00s |
| Timeout | timeout_2000ms | 2.00s |

Larger pool sizes (10-30) show better throughput for moderate loads (10-50 commands). Timeout protection works accurately within expected margins. Queueing scales linearly with command count. Safety execution is consistent without .bashrc interference. Resource usage scales linearly with sustained load.

#### Performance Visualization

Shell-pool uses empirical benchmarking with automated plot generation following 2026 data visualization best practices.

**Generate daemon plots after running benchmarks:**
```bash
python3 scripts/run_empirical_benchmarks.py
python3 scripts/generate_daemon_plots.py
```

**Generate library plots after running Criterion benchmarks:**
```bash
cargo bench
python3 scripts/generate_plots.py
```

**Generated daemon plots:**

![Daemon vs Bash Comparison](assets/daemon_vs_bash_comparison.png)

The daemon vs bash comparison plot demonstrates shell-pool's performance advantage:
- **X-axis**: Command count (10, 50, 100, 500, 1000 commands)
- **Left Y-axis**: Execution time in milliseconds with error bars showing standard deviation
- **Right Y-axis**: Speedup ratio (daemon over bash -c)
- **Average speedup**: 2.74x across all workloads

![Daemon Performance Scaling](assets/daemon_performance_scaling.png)

The performance scaling plot shows how execution time scales with command count:
- **X-axis**: Command count (logarithmic scale)
- **Y-axis**: Execution time in milliseconds (logarithmic scale)
- **Linear fits**: Daemon slope ~1.23 ms/cmd, Bash slope ~3.43 ms/cmd
- **Scaling behavior**: Both methods scale linearly, but daemon has lower overhead

**Key insights from daemon benchmarks:**
- Consistent 2.5-2.9x speedup across all workloads
- Linear scaling with minimal variance
- Unix socket IPC eliminates process spawning overhead
- Persistent process pool provides significant performance gains
- Stable performance with low standard deviation

**Generated library plots:**

![Benchmark Distributions](assets/benchmark_distributions.png)

The benchmark distributions plot provides statistical insights into shell-pool performance characteristics:

- **Top row (full width)**: Timeout protection accuracy distribution across different timeout settings (100ms, 500ms, 1000ms, 2000ms). Each box plot shows the five-number summary (minimum, first quartile, median, third quartile, maximum) of actual execution times. Red dashed lines indicate the expected timeout values. The tight clustering around expected values demonstrates accurate timeout enforcement with minimal overhead.

- **Bottom left**: Bash sequential execution distribution across command counts (10, 50, 100 commands). This plot shows how execution time scales with workload size. The linear progression indicates predictable performance scaling. The spread within each box represents natural variance from system load and process scheduling.

- **Bottom right**: Sustained load performance distribution showing how the pool handles continuous execution over time. This reveals memory stability and process reuse efficiency under sustained workloads.

**Key insights from distributions:**
- Timeout protection is accurate within 2-3% of configured values
- Execution time scales linearly with command count (O(n) complexity)
- Low variance indicates stable performance across different system conditions
- Pool reuse reduces process spawning overhead significantly

![Method Comparison](assets/method_comparison.png)

The method comparison plot demonstrates shell-pool's performance advantage over traditional shell calling methods:

- **X-axis**: Command count (10, 50, 100 commands)
- **Y-axis**: Mean execution time in milliseconds (logarithmic scale)
- **Error bars**: 95% confidence intervals showing statistical significance
- **Speedup annotation**: Average performance improvement ratio

**Performance comparisons:**
- Shell-pool vs Bash `-c`: 2.0-2.2x faster due to reduced process spawning overhead
- Shell-pool vs Python subprocess: 19-21x faster due to avoiding Python interpreter startup
- Shell-pool vs Node.js child_process: 25-29x faster due to avoiding Node.js runtime initialization

The logarithmic scale highlights the dramatic performance differences. The widening gap with increasing command count demonstrates shell-pool's compounding advantage from process pooling.

**Visualization features following 2026 best practices:**
- Box plots displaying five-number summary for distribution analysis
- 95% confidence intervals for statistical significance testing
- Reference lines for expected values and baseline comparisons
- Color-coded distributions for visual clarity
- Logarithmic scales for wide performance ranges
- Clear axis labels and statistical annotations
- Strategic use of full-width plots for important comparisons

**Test Coverage:**
```bash
cargo tarpaulin --out Html
```

For detailed benchmark methodology and results, see [docs/benchmarking.md](docs/benchmarking.md).

## CLI Commands

### exec

The exec command executes a shell command through the process pool.

```bash
shell-pool exec --command <COMMAND> [-- <TRAILING_ARGS>...] [--timeout <SECONDS>]
```

The command argument specifies the program to execute. Arguments can be provided before or after the `--` separator. The `--` separator is used when command arguments start with dashes, preventing them from being interpreted as shell-pool options. The timeout option sets a custom timeout in seconds for the command.

```bash
# Simple command
shell-pool exec --command echo --args "test"

# Command with dash arguments
shell-pool exec --command ls -- -la "/tmp"

# Custom timeout
shell-pool exec --command sleep --args "5" --timeout "1"
```

### chain

The chain command executes multiple commands sequentially.

```bash
shell-pool chain --commands "echo hello" "echo world"
```

Output:
```
Command 1:
  Exit code: 0
  Duration: 5ms
  Timed out: false
  STDOUT: hello

Command 2:
  Exit code: 0
  Duration: 3ms
  Timed out: false
  STDOUT: world
```

With custom timeout:
```bash
shell-pool chain --commands "echo first" "echo second" --timeout 10
```

### pipeline

The pipeline command executes commands with Unix pipe semantics, connecting stdout of one command to stdin of the next.

```bash
shell-pool pipeline --command "echo hello" --command "cat"
```

Output:
```
Exit code: 0
Duration: 8ms
Timed out: false
STDOUT: hello
```

Multi-command pipeline:
```bash
shell-pool pipeline --command "echo test" --command "cat" --command "cat"
```

### parallel

The parallel command executes multiple commands concurrently.

```bash
shell-pool parallel --command "echo hello" --command "echo world"
```

Output:
```
Command 1:
  Exit code: 0
  Duration: 4ms
  Timed out: false
  STDOUT: hello

Command 2:
  Exit code: 0
  Duration: 3ms
  Timed out: false
  STDOUT: world
```

### dag

The dag command executes commands with dependencies using a Directed Acyclic Graph.

```bash
shell-pool dag --nodes "echo first" --nodes "echo second"
```

Output:
```
Node 1:
  Exit code: 0
  Duration: 3ms
  STDOUT: first

Node 2:
  Exit code: 0
  Duration: 3ms
  STDOUT: second
```

### stats

The stats command shows current pool statistics.

```bash
shell-pool stats
```

The output includes the total pool size, the number of currently executing commands, and the number of available execution slots.

### benchmark

The benchmark command runs a performance comparison between pool execution and cold process spawning.

```bash
shell-pool benchmark [--iterations <N>]
```

The iterations option specifies the number of benchmark iterations. The default is 10 iterations. The benchmark reports the average execution time for both pool and cold execution, along with the calculated speedup percentage.

## Configuration

Configuration is handled through environment variables. The `SHELL_POOL_SIZE` variable sets the maximum number of concurrent commands. The default value is 10. The `SHELL_POOL_IDLE_TIMEOUT` variable sets the idle timeout in seconds for pool processes. This feature is not yet implemented. The `SHELL_POOL_COMMAND_TIMEOUT` variable sets the default command timeout in seconds. The default value is 2. The `AGENT_HOOKS_DEBUG` variable enables debug logging when set to true.

```bash
export SHELL_POOL_SIZE=20
export SHELL_POOL_COMMAND_TIMEOUT=5
export AGENT_HOOKS_DEBUG=true
shell-pool exec --command echo --args "test"
```

## Performance

### Performance Targets

The cold spawn baseline for a bash process is approximately 50-100ms. The target for pool reuse is less than 10ms for a warm shell. The overall goal is less than 50ms for hook execution with the pool. Memory usage should remain under 100MB for a pool of 10 shells. Pool initialization should complete in less than 1 second.

## Safety Features

### No .bashrc Sourcing

The tool does not source .bashrc files in background processes. This prevents hangs that can occur from user shell customizations. The previous bash shell-pool.sh implementation had this issue.

### No Named Pipes

The tool uses direct process spawning without named pipes or fifos. This approach avoids blocking I/O issues that can occur with pipe-based communication.

### Hard Timeouts

All commands have configurable hard timeouts. The default timeout is 2 seconds. This prevents commands from hanging indefinitely.

### Process Isolation

Each command runs in isolation. There is no shared state between executions. This prevents one command from affecting another.

### Graceful Degradation

When the pool is exhausted, commands wait for available permits rather than failing. This allows the system to handle load spikes without rejecting requests.

### Fallback Support

The tool supports fallback to cold process spawning if the pool fails or for one-off commands. This provides flexibility in different usage scenarios.

```mermaid
graph TB
    subgraph "Safety Layers"
        Layer1[No .bashrc Sourcing]
        Layer2[No Named Pipes]
        Layer3[Hard Timeouts]
        Layer4[Process Isolation]
        Layer5[Graceful Degradation]
    end

    Request[Command Request] --> Layer1
    Layer1 --> Layer2
    Layer2 --> Layer3
    Layer3 --> Layer4
    Layer4 --> Layer5
    Layer5 --> Execution[Safe Execution]

    style Execution fill:#e1ffe1
```

## Integration

### Bash Integration

Add to `~/.bashrc` for agent hooks:

```bash
# Shell Pool Integration
if command -v shell-pool &> /dev/null; then
    export SHELL_POOL_SIZE=10
    export SHELL_POOL_COMMAND_TIMEOUT=2
    export AGENT_HOOKS_DEBUG=false
fi
```

### Agent Hooks Integration

Replace direct command execution with shell-pool:

**Before:**
```bash
journalctl -n 8 --no-pager --output json
```

**After:**
```bash
shell-pool exec --command journalctl -- -n "8" --no-pager --output "json"
```

## Library Mode

The tool can also be used as a Rust library:

```rust
use shell_pool::{config::Config, executor::CommandExecutor, pool::ProcessPool};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = Config::from_env();
    let pool = ProcessPool::from_config(&config);
    
    let result = pool.execute("echo", &["test"]).await?;
    println!("Exit code: {}", result.exit_code);
    
    pool.shutdown();
    Ok(())
}
```

**Library Components:**
- `Config`: Configuration structures with environment variable support
- `ProcessPool`: Process pool with semaphore-based concurrency
- `CommandExecutor`: Direct command execution with timeout
- `CommandResult`: Structured result with exit code, stdout, stderr, duration
- `ChainCommand`: Command wrapper for chain execution
- `CommandChain`: Sequential command execution
- `Pipeline`: Unix pipe-style command chaining
- `Dag`: Directed acyclic graph for complex dependencies

### Command Chaining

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
        println!("Command {}: {}", i, result.stdout);
    }
    
    pool.shutdown();
    Ok(())
}
```

### Runtime Features

shell-pool supports two async runtime backends via Cargo features:

- **tokio-runtime** (default): Uses tokio async runtime with full daemon support
- **smol-runtime**: Uses smol async runtime for lightweight async execution

**Using tokio runtime (default):**
```toml
[dependencies]
shell-pool = { path = "../tools/shell-pool", features = ["tokio-runtime"] }
```

**Using smol runtime:**
```toml
[dependencies]
shell-pool = { path = "../tools/shell-pool", features = ["smol-runtime"] }
```

**Runtime differences:**
- tokio-runtime: Full daemon support with signal handling and Unix socket IPC
- smol-runtime: Library-only mode (daemon disabled), uses async-process for command execution
- Both runtimes support the same `ProcessPool` and `CommandExecutor` APIs
- smol-runtime currently does not implement timeout protection (planned for future)

The smol runtime is designed for integration with services like Blitz that use smol as their primary async runtime.

## Vendor Dependencies

All dependencies are vendored from `./vendor`:

- **tokio** (vendor/tokio/tokio): Async runtime with process features
- **async-process** (vendor/async-process): Alternative async process spawning
- **serde, serde_json** (vendor/serde, vendor/serde_json): Serialization
- **clap** (vendor/clap): CLI argument parsing
- **thiserror** (vendor/thiserror): Error handling
- **tracing** (crates.io): Logging (workspace structure issue, using crates.io)
- **tempfile** (vendor/tempfile): Test fixtures

## Rust Application Features

- edition = "2024"
- rust-version = "1.85"
- Modern async/await patterns with tokio
- Proper error handling without unwrap() abuse
- Unsafe blocks for env var operations

## Testing

Run integration tests:
```bash
cd tools/shell-pool
cargo test --release
```

**Test Coverage:**
- executor_basic: Basic command execution
- executor_timeout: Timeout behavior
- pool_basic: Pool execution
- pool_stats: Pool statistics
- pool_concurrent: Concurrent execution
- config_from_env: Environment variable configuration
- chain_basic: Command chaining
- chain_with_timeout: Chain with timeout
- chain_empty: Empty chain
- chain_single_command: Single command chain
- chain_failure_propagates: Error propagation

All tests pass successfully.

## License

MIT
