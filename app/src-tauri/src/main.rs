// Don't open a console window alongside the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    familiar_app_lib::run()
}
