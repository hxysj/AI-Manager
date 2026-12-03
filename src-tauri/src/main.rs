#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if monkey_thief_lib::run_browser_host() {
        return;
    }
    monkey_thief_lib::run()
}
