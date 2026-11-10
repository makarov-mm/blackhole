//! Real-time Schwarzschild black-hole renderer.
//!
//! The whole image is one full-screen triangle whose fragment shader
//! (`shaders/blackhole.frag`) traces photons backwards along their bent paths.

mod app;
mod camera;
mod graphics;
mod math;
mod render;

use std::process::ExitCode;

fn main() -> ExitCode {
    match app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("blackhole: {err}");
            ExitCode::FAILURE
        }
    }
}
