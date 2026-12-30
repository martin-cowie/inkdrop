//! Records the date of the build for the About window.
//!
//! No `rerun-if` directives are given, so Cargo reruns this whenever a file in
//! the package changes.

use std::process::Command;

fn main() {
    let date = Command::new("date")
        .args(["-u", "+%Y-%m-%d"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=INKDROP_BUILD_DATE={date}");
}
