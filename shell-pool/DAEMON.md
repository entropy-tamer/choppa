# Shell-Pool Daemon

The shell-pool daemon provides a persistent process pool for efficient shell command execution, designed for AI agent integration and other scenarios requiring repeated command execution.

## Overview

The daemon runs as a long-running process that maintains a pool of shell processes, eliminating the overhead of creating new processes for each command. This is particularly useful for AI agents that need to execute many shell commands in sequence.

## Starting the Daemon

### Basic Usage

```bash
shell-pool daemon
```

This starts the daemon with default settings:
- Socket: `/run/user/$UID/shell-pool.sock` (or `/tmp/shell-pool.sock` if UID not set)
- Protocol: Simple text protocol
- Pool size: 10 processes
- Command timeout: 2 seconds

### Custom Socket Path

```bash
shell-pool daemon --socket-path /custom/path/shell-pool.sock
```

### JSON-RPC Protocol

```bash
shell-pool daemon --json-rpc
```

Enables JSON-RPC protocol for structured communication.

### Environment Variables

- `SHELL_POOL_SOCKET_PATH`: Custom socket path
- `SHELL_POOL_SIZE`: Pool size (default: 10)
- `SHELL_POOL_COMMAND_TIMEOUT`: Command timeout in seconds (default: 2)
- `SHELL_POOL_IDLE_TIMEOUT`: Idle timeout in seconds (default: 3600)
- `AGENT_HOOKS_DEBUG`: Enable debug logging (true/false)

## Session Management

The daemon supports session management for persistent shell context across connections. Sessions allow you to maintain environment variables and other state between command executions.

### Creating a Session

**JSON-RPC Request:**
```json
{
  "jsonrpc": "2.0",
  "method": "session_create",
  "params": {
    "name": "my_session",
    "env_vars": {
      "PATH": "/custom/path",
      "API_KEY": "secret"
    }
  },
  "id": 1
}
```

**Response:**
```json
{
  "jsonrpc": "2.0",
  "result": {
    "session_id": "session_550e8400-e29b-41d4-a716-446655440000"
  },
  "id": 1
}
```

### Listing Sessions

**JSON-RPC Request:**
```json
{
  "jsonrpc": "2.0",
  "method": "session_list",
  "params": {},
  "id": 2
}
```

**Response:**
```json
{
  "jsonrpc": "2.0",
  "result": [
    {
      "id": "session_550e8400-e29b-41d4-a716-446655440000",
      "name": "my_session",
      "env_vars": {
        "PATH": "/custom/path",
        "API_KEY": "secret"
      },
      "created_at": 1713273600
    }
  ],
  "id": 2
}
```

### Destroying a Session

**JSON-RPC Request:**
```json
{
  "jsonrpc": "2.0",
  "method": "session_destroy",
  "params": {
    "session_id": "session_550e8400-e29b-41d4-a716-446655440000"
  },
  "id": 3
}
```

**Response:**
```json
{
  "jsonrpc": "2.0",
  "result": {
    "destroyed": true
  },
  "id": 3
}
```

### Using Sessions with Commands

When executing commands, you can specify a session ID to use that session's environment variables:

```json
{
  "jsonrpc": "2.0",
  "method": "execute",
  "params": {
    "command": "git",
    "args": ["status"],
    "timeout": 5,
    "session_id": "session_550e8400-e29b-41d4-a716-446655440000"
  },
  "id": 4
}
```

## Protocols

### Simple Protocol (Default)

The simple protocol accepts plain text commands and returns formatted output.

**Request:**
```
echo "hello world"
```

**Response:**
```
Exit code: 0
Duration: 5ms
Timed out: false

=== STDOUT ===
hello world

=== STDERR ===

```

### JSON-RPC Protocol

JSON-RPC provides structured request/response format for programmatic access.

**Execute Command**

```json
{
  "jsonrpc": "2.0",
  "method": "execute",
  "params": {
    "command": "git",
    "args": ["status"],
    "timeout": 5,
    "working_dir": "/home/user/project"
  },
  "id": 1
}
```

**Response:**
```json
{
  "jsonrpc": "2.0",
  "result": {
    "exit_code": 0,
    "stdout": "...",
    "stderr": "",
    "duration_ms": 123,
    "timed_out": false
  },
  "id": 1
}
```

**Get Statistics**

```json
{
  "jsonrpc": "2.0",
  "method": "stats",
  "params": {},
  "id": 2
}
```

**Response:**
```json
{
  "jsonrpc": "2.0",
  "result": {
    "active": 2,
    "idle": 8,
    "total": 10
  },
  "id": 2
}
```

**Ping**

```json
{
  "jsonrpc": "2.0",
  "method": "ping",
  "params": {},
  "id": 3
}
```

**Response:**
```json
{
  "jsonrpc": "2.0",
  "result": {
    "status": "ok"
  },
  "id": 3
}
```

## Signal Handling

The daemon handles graceful shutdown on:
- `SIGINT` (Ctrl+C)
- `SIGTERM`

On shutdown, the daemon:
1. Stops accepting new connections
2. Removes the Unix socket
3. Shuts down the process pool
4. Logs completion

## Client Integration

### Simple Unix Socket Client (Python)

```python
import socket

sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.connect('/run/user/1000/shell-pool.sock')

sock.sendall(b'echo "hello"\n')
response = sock.recv(4096)
print(response.decode())

sock.close()
```

### JSON-RPC Client (Python)

```python
import socket
import json

sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.connect('/run/user/1000/shell-pool.sock')

request = {
    "jsonrpc": "2.0",
    "method": "execute",
    "params": {
        "command": "ls",
        "args": ["-la"],
        "timeout": 5
    },
    "id": 1
}

sock.sendall(json.dumps(request).encode())
response = sock.recv(4096)
result = json.loads(response.decode())
print(result)

sock.close()
```

## Rust Client Library

The shell-pool crate includes a Rust client library for easy daemon integration.

### Basic Usage

```rust
use shell_pool::ShellPoolClient;

// Create client with custom socket path
let mut client = ShellPoolClient::new("/run/user/1000/shell-pool.sock".into());

// Or use environment variable
let mut client = ShellPoolClient::from_env().unwrap();
```

### Execute Commands

```rust
let result = client.execute(
    "git",
    &["status"],
    Some(5),
    Some("/home/user/project"),
    None
).await?;

println!("Exit code: {}", result.exit_code);
println!("Output: {}", result.stdout);
```

### Get Statistics

```rust
let stats = client.stats().await?;
println!("Total: {}", stats.total);
println!("Active: {}", stats.active);
println!("Idle: {}", stats.idle);
```

### Health Check

```rust
let is_healthy = client.ping().await?;
```

### Session Management

```rust
// Create session
let session_id = client.session_create("my_session", None).await?;

// List sessions
let sessions = client.session_list().await?;

// Destroy session
let destroyed = client.session_destroy(&session_id).await?;
```

## Architecture

The daemon uses:
- **Unix Domain Sockets**: Local IPC for efficient communication
- **Tokio**: Async runtime for concurrent connection handling
- **Arc<ProcessPool>**: Thread-safe shared pool across connections
- **Signal Handling**: Graceful shutdown on SIGINT/SIGTERM

## Use Cases

### AI Agent Integration

AI agents can connect to the daemon and execute commands without process creation overhead, improving performance for command-heavy workflows.

### Batch Processing

Execute multiple commands in sequence with persistent shell context.

### Development Tools

IDE extensions and development tools can use the daemon for fast command execution.

## Systemd Integration

The shell-pool daemon can be installed as a systemd service for automatic startup and management.

### Installation

```bash
cd /home/kade/reynard
./deployment-scripts/install-shell-pool-daemon.sh [username]
```

This will:
- Install the systemd service and socket files
- Enable socket activation (daemon starts on first connection)
- Configure the service to run as the specified user

### Service Files

**shell-pool-daemon.service:**
- Runs the daemon with JSON-RPC enabled
- Configurable environment variables
- Auto-restart on failure
- Journal logging

**shell-pool-daemon.socket:**
- Socket activation support
- Per-user socket at `/run/user/<uid>/shell-pool.sock`
- Secure permissions (0600)

### Management

```bash
# Check status
systemctl status shell-pool-daemon@$USERNAME.service

# View logs
journalctl -u shell-pool-daemon@$USERNAME.service -f

# Restart service
systemctl restart shell-pool-daemon@$USERNAME.service

# Stop service
systemctl stop shell-pool-daemon@$USERNAME.service

# Disable auto-start
systemctl disable shell-pool-daemon@$USERNAME.service
```

### Configuration

Environment variables can be set in the service file:
- `SHELL_POOL_SOCKET_PATH`: Custom socket path
- `SHELL_POOL_SIZE`: Pool size (default: 10)
- `SHELL_POOL_COMMAND_TIMEOUT`: Command timeout (default: 2)
- `SHELL_POOL_IDLE_TIMEOUT`: Idle timeout (default: 3600)
- `AGENT_HOOKS_DEBUG`: Enable debug logging

## Troubleshooting

### Socket Already Exists

If the daemon fails to start due to an existing socket:
```bash
rm /run/user/$UID/shell-pool.sock
```

### Connection Refused

Ensure the daemon is running and the socket path is correct:
```bash
ls -la /run/user/$UID/shell-pool.sock
```

### Permission Denied

Ensure you have write permissions to the socket directory:
```bash
mkdir -p /run/user/$UID
chmod 755 /run/user/$UID
```

## Performance

The daemon provides performance benefits by:
- Reusing shell processes (no fork/exec overhead)
- Async connection handling (concurrent clients)
- Configurable pool size (balance memory vs concurrency)

Typical performance improvement: 2-3x faster than direct shell execution for repeated commands.
