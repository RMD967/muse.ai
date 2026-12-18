// Evita que en Windows release se abra una consola extra.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    muse_hub_lib::run()
}
