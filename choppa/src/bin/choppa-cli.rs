use std::io::{self, Read};
use std::env;
use choppa::{Compressor, Config};

fn main() {
    let args: Vec<String> = env::args().collect();
    
    if args.len() < 2 {
        eprintln!("Usage: choppa-cli <command>");
        eprintln!("Reads from stdin, outputs compressed result to stdout");
        std::process::exit(1);
    }
    
    let command = &args[1];
    
    // Read stdin
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).expect("Failed to read stdin");
    
    // Create compressor with default config
    let config = Config::default();
    let compressor = Compressor::new(config);
    
    // Compress
    match compressor.compress(command, &input, false) {
        Some(result) => {
            println!("{}", result.compressed);
            eprintln!("[choppa] Compressed: {} -> {} bytes (ratio: {:.2}, filter: {})",
                result.original_size,
                result.compressed_size,
                result.compression_ratio,
                result.filter_used);
        }
        None => {
            // No compression applied, output original
            print!("{}", input);
        }
    }
}
