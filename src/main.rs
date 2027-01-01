#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod side;
#[cfg(windows)]
mod win;

fn main() {
    #[cfg(windows)]
    win::main();
    #[cfg(not(windows))]
    println!("Peeko runs on Windows.");
}
