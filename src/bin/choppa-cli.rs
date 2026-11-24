use serde::Serialize;
use std::env;
use std::io::{self, Read};

/// The machine-readable reply. `stdout` is the exact text the caller should
/// use; the human mode's `println!` would append a newline that changes tool
/// output, so this mode writes JSON with no trailing newline at all.
#[derive(Serialize)]
struct JsonOutput {
    compressed: bool,
    stdout: String,
    filter: String,
    original_size: usize,
    compressed_size: usize,
    stripped: usize,
}

/// The decorative-glyph count the agent's homoglyph detector would otherwise
/// report. Mirrors the count in the daemon's `compress_captured`: both hosts
/// must report the same number for the same payload.
fn count_decorative(text: &str) -> usize {
    text.chars()
        .filter(|c| {
            matches!(*c as u32,
                0x2190..=0x21FF | 0x2300..=0x23FF | 0x2500..=0x257F
                    | 0x2580..=0x259F | 0x25A0..=0x25FF | 0x2600..=0x26FF
                    | 0x2700..=0x27BF | 0x2B00..=0x2BFF | 0x00A0..=0x00BF
                    | 0x001B)
        })
        .count()
}

fn emit(payload: &JsonOutput) {
    match serde_json::to_string(payload) {
        Ok(json) => print!("{json}"),
        Err(error) => {
            eprintln!("[choppa] JSON serialization failed: {error}");
            std::process::exit(1);
        }
    }
}

fn usage() {
    eprintln!("Usage: choppa-cli [--stats] [--json] <command>");
    eprintln!("Reads from stdin, outputs compressed result to stdout");
    eprintln!("Options:");
    eprintln!("  --stats    Show compression statistics to stderr");
    eprintln!("  --json     Emit one JSON object on stdout, with no trailing newline");
    eprintln!("  --help, -h Show this help message");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut show_stats = false;
    let mut json = false;
    let mut command: Option<String> = None;
    let mut terminator = false;

    // Flags are parsed only before the first positional, and `--` ends flag
    // parsing. A command beginning with `--stats` used to be swallowed as a
    // flag; the JSON mode cannot afford that ambiguity.
    for arg in args.iter().skip(1) {
        if !terminator && arg == "--" {
            terminator = true;
        } else if !terminator && (arg == "--help" || arg == "-h") {
            usage();
            return;
        } else if !terminator && arg == "--stats" {
            show_stats = true;
        } else if !terminator && arg == "--json" {
            json = true;
        } else if command.is_none() {
            command = Some(arg.clone());
        }
    }

    let Some(command) = command else {
        if args.len() < 2 {
            usage();
        } else {
            eprintln!("Error: command required");
        }
        std::process::exit(1);
    };

    // Read stdin
    let mut input = String::new();
    io::stdin()
        .read_to_string(&mut input)
        .expect("Failed to read stdin");

    // Create compressor with default config
    let config = choppa::Config::default();
    let compressor = choppa::Compressor::new(config);

    // Compress
    if let Some(result) = compressor.compress(&command, &input, false) {
        if json {
            // The daemon reports a filter only when one actually claimed the
            // payload. auto_detect and redact are not named filters; wearing
            // their name would make the tool badge claim work that did not
            // happen.
            let named = result.filter_used != "auto_detect"
                && result.filter_used != "redact"
                && !result.filter_used.is_empty();
            emit(&JsonOutput {
                compressed: true,
                stdout: result.compressed,
                filter: if named {
                    result.filter_used
                } else {
                    String::new()
                },
                original_size: result.original_size,
                compressed_size: result.compressed_size,
                stripped: count_decorative(&input),
            });
        } else {
            println!("{}", result.compressed);
            if show_stats {
                eprintln!(
                    "[choppa] Compressed: {} -> {} bytes (ratio: {:.2}, filter: {})",
                    result.original_size,
                    result.compressed_size,
                    result.compression_ratio,
                    result.filter_used
                );
            }
        }
    } else if json {
        let original_size = input.len();
        let stripped = count_decorative(&input);
        emit(&JsonOutput {
            compressed: false,
            stdout: input,
            filter: String::new(),
            original_size,
            compressed_size: original_size,
            stripped,
        });
    } else {
        // No compression applied, output original
        print!("{input}");
        if show_stats {
            eprintln!("[choppa] No compression applied");
        }
    }
}
