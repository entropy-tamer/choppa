use std::io::{self, Read};
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    
    // Handle help flag
    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h") {
        eprintln!("Usage: choppa-cli [--stats] <command>");
        eprintln!("Reads from stdin, outputs compressed result to stdout");
        eprintln!("Options:");
        eprintln!("  --stats    Show compression statistics to stderr");
        eprintln!("  --help, -h Show this help message");
        std::process::exit(0);
    }
    
    if args.len() < 2 {
        eprintln!("Usage: choppa-cli [--stats] <command>");
        eprintln!("Reads from stdin, outputs compressed result to stdout");
        eprintln!("Options:");
        eprintln!("  --stats    Show compression statistics to stderr");
        eprintln!("  --help, -h Show this help message");
        std::process::exit(1);
    }
    
    // Parse arguments
    let mut show_stats = false;
    let mut command_idx = 1;
    
    if args.len() > 1 && args[1] == "--stats" {
        show_stats = true;
        command_idx = 2;
    }
    
    if args.len() <= command_idx {
        eprintln!("Error: command required");
        std::process::exit(1);
    }
    
    let command = &args[command_idx];
    
    // Read stdin
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).expect("Failed to read stdin");
    
    // Create compressor with default config
    let config = choppa::Config::default();
    let compressor = choppa::Compressor::new(config);
    
    // Compress
    match compressor.compress(command, &input, false) {
        Some(result) => {
            println!("{}", result.compressed);
            if show_stats {
                eprintln!("[choppa] Compressed: {} -> {} bytes (ratio: {:.2}, filter: {})",
                    result.original_size,
                    result.compressed_size,
                    result.compression_ratio,
                    result.filter_used);
            }
        }
        None => {
            // No compression applied, output original
            print!("{}", input);
            if show_stats {
                eprintln!("[choppa] No compression applied");
            }
        }
    }
}
