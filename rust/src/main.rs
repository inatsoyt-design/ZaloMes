#![windows_subsystem = "windows"]
mod logic;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod update;
#[cfg(windows)]
mod zalopc;

fn main() {
    #[cfg(windows)]
    app::run();
}
