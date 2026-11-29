#![allow(dead_code)]

/// The one type config.rs takes from elsewhere, as edges.rs defines it.
mod edges {
    use serde::{Deserialize, Serialize};
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum Side {
        Left,
        Right,
    }
}

#[path = "../../../../src-tauri/src/config.rs"]
mod config;

fn main() {
    println!("{}", serde_json::to_string_pretty(&config::Config::default()).unwrap());
}
