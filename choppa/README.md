# choppa

Choppa compresses verbose CLI output before AI agents process it, reducing token usage by 50-95%. The library provides command-specific filters for common development tools, automatic output format detection, and sensitive data redaction. Originally ported from [chop](https://github.com/AgusRdz/chop), choppa is now a Rust library optimized for performance with minimal overhead.

The compression process works by analyzing the command that generated the output, selecting an appropriate filter, and applying compression strategies tailored to that command's typical output format. When no command-specific filter exists, choppa falls back to auto-detection which identifies JSON structures, log patterns, or plain text and applies generalized compression.

## Architecture

Choppa's architecture centers around three main components: the compressor, configuration system, and filter modules. The compressor coordinates the compression workflow, the configuration system determines when and how to compress, and the filter modules implement command-specific compression logic.

```mermaid
graph TD
    A[Command Output] --> B{Compressor}
    B --> C{Config Check}
    C -->|Disabled| D[Pass Through]
    C -->|Enabled| E{Command Filter?}
    E -->|Yes| F[Apply Specific Filter]
    E -->|No| G[Auto-Detect Format]
    F --> H[Redact Sensitive Data]
    G --> H
    H --> I[Compression Result]
    I --> J[Compressed Output]
```

The filter system contains over 60 specialized modules for different CLI tools. Each filter understands the structure of its target command's output and applies compression strategies that preserve essential information while removing redundant details. For example, git status filters focus on file change summaries, while docker ps filters prioritize container state over detailed columnar output.

## Configuration

Configuration controls compression behavior through three main parameters: enable/disable state, compression mode, and compression level. The compression mode determines the overall aggressiveness, with conservative mode preserving more detail and aggressive mode maximizing token savings. Compression level provides fine-grained control per command, allowing specific commands to be compressed more or less aggressively than the default.

```rust
use choppa::{Compressor, Config, CompressionMode, CompressionLevel};

let config = Config {
    enabled: true,
    mode: CompressionMode::Conservative,
    default_level: CompressionLevel::Medium,
    disabled_commands: vec!["git diff".to_string()],
    ..Default::default()
};

let compressor = Compressor::new(config);
```

Per-command overrides allow customizing compression behavior for specific commands. This is useful when certain commands produce output that should always be preserved or when a command benefits from different compression settings than the default.

```mermaid
graph LR
    A[Config] --> B[Global Settings]
    A --> C[Command Overrides]
    B --> D[Mode]
    B --> E[Default Level]
    B --> F[Disabled Commands]
    C --> G[Command-Specific]
    C --> H[Custom Filters]
```

## Compression Modes

The conservative mode applies minimal compression, preserving most structural information while removing obvious redundancies. This mode is appropriate when the AI needs detailed context from command output. Aggressive mode maximizes token savings by applying more aggressive compression strategies, suitable when the AI only needs high-level summaries. Off mode disables compression entirely, passing output through unchanged.

Compression levels provide additional granularity within each mode. None level skips compression, low level applies minimal compression, medium level balances detail and savings, and high level maximizes compression. These levels can be set globally or overridden per-command to fine-tune behavior.

## Auto-Detection

When no command-specific filter exists, choppa attempts to automatically detect the output format and apply appropriate compression. The auto-detection system identifies JSON structures by parsing the output and checking if it forms valid JSON. For JSON output, choppa applies structural compression that preserves the schema while reducing redundant fields.

Log detection identifies structured log output by looking for common patterns like timestamps, log levels, and repeated formatting. When logs are detected, choppa shows the first and last few lines with a summary of hidden lines, preserving error context while reducing verbose informational messages. Plain text fallback applies simple truncation for unstructured output.

## Redaction

Sensitive data redaction protects secrets from being exposed in compressed output. The redaction system identifies common sensitive patterns like API keys, passwords, tokens, and authentication headers. When these patterns are detected, the values are replaced with `[REDACTED]` markers.

Redaction applies to both headers in HTTP-style output and fields in JSON structures. For JSON, the system recursively traverses the structure and redacts any field names that match sensitive keywords. Environment variable lists receive special handling, redacting values for variables with sensitive names while preserving non-sensitive environment configuration.

## Performance

Choppa is designed for minimal performance overhead. Benchmark measurements on release builds show auto-detection completes in approximately 185 nanoseconds, JSON compression in 753 nanoseconds, and git status compression in 513 nanoseconds. Memory allocation overhead is less than 1MB, making choppa suitable for use in performance-sensitive contexts.

The filter system uses lazy_static for regex compilation, ensuring regex patterns are compiled once at startup rather than on each compression call. Command matching uses string prefix checks and simple contains operations rather than complex parsing, keeping the dispatch path fast.

## Supported Commands

Choppa includes filters for git commands including status, log, diff, branch, clone, fetch, pull, push, and stat. Docker commands supported include ps, images, build, logs, pull, rmi, diff, history, inspect, network, stats, system, top, and volume. Package manager filters exist for npm, cargo, pip, yarn, pnpm, bun, poetry, and composer.

Infrastructure tools supported include kubectl (logs, get, describe, apply), terraform (plan, apply, init), helm, argocd, and flux. Cloud provider filters exist for AWS (S3, EC2, CloudWatch logs), GCloud (compute instances), and Azure (VMs, resources). Linting and testing tools include pytest, rspec, rubocop, ruff, mypy, eslint, tsc, and golangci-lint.

## Installation

Add choppa as a dependency in Cargo.toml using a path reference for local development or a version constraint for production use.

```toml
[dependencies]
choppa = { path = "../../tools/choppa" }
```

## Usage

The primary API is the Compressor struct which accepts a Config and provides a compress method. The compress method takes the command string, output text, and a boolean indicating whether the output is from stderr. It returns an Option containing CompressionResult with the compressed output, size metrics, timing information, and the filter name used.

```rust
use choppa::{Compressor, Config, CompressionMode};

let config = Config {
    enabled: true,
    mode: CompressionMode::Conservative,
    ..Default::default()
};

let compressor = Compressor::new(config);

if let Some(result) = compressor.compress("git status", output, false) {
    println!("Compressed: {}", result.compressed);
    println!("Compression ratio: {:.2}%", result.compression_ratio * 100.0);
}
```

## Runtime Support

Choppa defaults to the smol async runtime for compatibility with shell-pool and blitz services. The smol runtime provides lightweight async operations suitable for the compression workload. Tokio runtime support is planned for broader compatibility with services using the tokio ecosystem. See [issue #3](https://git.sly.so/kade/choppa/issues/3) for tokio runtime implementation status.

## Related Issues

- [Issue #1](https://git.sly.so/kade/choppa/issues/1): Main choppa adoption and integration into agent workflows
- [Issue #2](https://git.sly.so/kade/choppa/issues/2): Token tracking with database scaffolds for monitoring compression effectiveness
- [Issue #3](https://git.sly.so/kade/choppa/issues/3): Tokio runtime support for services using tokio ecosystem
- [Issue #4](https://git.sly.so/kade/choppa/issues/4): Comprehensive testing suite expansion for all 60+ filters

## License

MIT
