//! Writes the web page's theme files from the app's own themes and glass.
//!
//! ```bash
//! cargo run --example site-styles            # into site/
//! cargo run --example site-styles -- out/    # into another directory
//! ```
//!
//! The files are committed, and a test fails when they are out of date, so
//! run this after changing a theme or the glass.

use std::path::PathBuf;

use sonibar::ui::site;

fn main() -> std::io::Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .map_or_else(|| PathBuf::from("site"), PathBuf::from);
    std::fs::create_dir_all(&dir)?;
    for (name, contents) in [
        ("theme.css", site::stylesheet()),
        ("theme.js", site::script()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, contents)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
