# choppa

CLI output compressor for AI agents, ported from [chop](https://github.com/AgusRdz/chop).

## Overview

choppa compresses verbose CLI output (build logs, test results, container listings, git diffs) before AI agents see it, saving 50-95% of tokens.

## Features

- **60+ built-in filters:** git, docker, npm, cargo, pytest, kubectl, terraform, and more
- **Auto-detection:** Automatically detects output format and applies appropriate compression
- **Redaction:** Automatically redacts sensitive data (passwords, tokens, api_keys)
- **Configurable:** Per-command compression level overrides
- **Performance:** <5ms overhead, <1MB memory allocation

## Installation

Add to `Cargo.toml`:

```toml
[dependencies]
choppa = { path = "../../tools/choppa" }
```

## Usage

### CLI Usage

```bash
# Basic usage - compress output without stats
echo "git status output" | choppa-cli "git status"

# With compression statistics
echo "git status output" | choppa-cli --stats "git status"

# Show help
choppa-cli --help
```

**CLI Options:**
- `--stats`: Show compression statistics to stderr
- `--help, -h`: Show help message

### Library Usage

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

## Configuration

```rust
use choppa::{Config, CompressionMode, CompressionLevel};

let config = Config {
    enabled: true,
    mode: CompressionMode::Aggressive,
    default_level: CompressionLevel::High,
    disabled_commands: vec!["git diff".to_string()],
    ..Default::default()
};
```

## Supported Commands

- **git:** status, log, diff, branch, fetch
- **docker:** ps, build, images, logs
- **npm:** install, list, test
- **cargo:** build, test, check
- **pytest:** test output
- **kubectl:** logs, get, describe
- **terraform:** plan, apply
- And 50+ more

## Performance

Benchmark results (measured on release build):
- **auto_detect:** ~185ns
- **json_compress:** ~753ns
- **git_status compression:** ~513ns
- **Memory overhead:** <1MB additional allocation
- **Token savings:** 50-95% depending on command

## Runtime Support

- **Default:** smol runtime (for shell-pool and blitz)
- **Future:** tokio runtime (see issue #637)

## Related Issues

- #635: Main choppa adoption issue
- #636: Token tracking with database scaffolds
- #637: Tokio runtime support
- #639: Comprehensive testing suite

## License

MIT
