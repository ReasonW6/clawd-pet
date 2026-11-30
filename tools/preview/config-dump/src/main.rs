#![allow(dead_code)]

/// What config.rs takes from elsewhere: Side, as edges.rs defines it.
mod edges {
    use serde::{Deserialize, Serialize};
    // A copy of `edges::Side`: keep the variants and their serde names in step with it,
    // or the defaults dumped here quietly drift from the real config.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Side {
        Left,
        Right,
    }
}

/// Config::save writes through memory::write; the dump never saves.
mod memory {
    pub fn write(path: &std::path::Path, text: &str) -> std::io::Result<()> {
        std::fs::write(path, text)
    }
}

#[path = "../../../../src-tauri/src/config.rs"]
mod config;

fn main() {
    println!("{}", serde_json::to_string_pretty(&config::Config::default()).unwrap());
}
