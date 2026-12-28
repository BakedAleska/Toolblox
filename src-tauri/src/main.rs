//! Toolblox executable entry point.

// Only `tauri dev` keeps a console. Installed Canary builds are debug builds without one.
#![cfg_attr(not(all(debug_assertions, dev)), windows_subsystem = "windows")]

fn main() {
    toolblox_lib::run()
}
