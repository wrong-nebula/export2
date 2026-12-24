//! Desktop entrypoint for Export².

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    export2_desktop_lib::run();
}
