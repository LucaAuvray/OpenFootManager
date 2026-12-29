//! `openfootmanager`: the game in a window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    ofm_app::run()
}
