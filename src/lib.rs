pub mod compression;
pub mod config;
pub mod filters;

pub use compression::{Compressor, CompressionResult};
pub use config::{Config, CompressionLevel, CompressionMode};
