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

/// Config loads and saves through store.rs; the dump does neither.
mod store {
    pub fn load<T: Default>(_path: &std::path::Path) -> T {
        T::default()
    }
    pub fn write(_path: &std::path::Path, _text: &str) -> std::io::Result<()> {
        Ok(())
    }
}

#[path = "../../../../src-tauri/src/config.rs"]
mod config;

fn main() {
    println!("{}", serde_json::to_string_pretty(&config::Config::default()).unwrap());
}
