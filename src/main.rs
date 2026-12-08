//! Auto-brightness: samples ambient light from the webcam and adjusts screen brightness.
//! Run with `cargo run` to see a console with readings. Ctrl+C to stop.
// Release builds (the installed exe) run in the background without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use brightness::blocking::{Brightness, brightness_devices};
use nokhwa::Camera;
use nokhwa::pixel_format::LumaFormat;
use nokhwa::utils::{CameraIndex, RequestedFormat, RequestedFormatType};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::{thread, time::Duration};

const REPO: &str = "Sapfire151/Auto-brightness-for-Windows-10";
// Set by the GitHub release workflow; local builds have none and never self-update.
const BUILD_SHA: Option<&str> = option_env!("GIT_SHA");
const UPDATE_EVERY_SAMPLES: u32 = 720; // 720 x 5 s = 1 hour

// Calibration: camera average luma (0-255) that counts as "dark room" / "bright room".
// Watch the printed `luma` values in your darkest and brightest conditions and adjust these.
const DARK_LUMA: f32 = 30.0;
const BRIGHT_LUMA: f32 = 170.0;
const MIN_BRIGHTNESS: f32 = 10.0;
const MAX_BRIGHTNESS: f32 = 100.0;
const SAMPLE_EVERY: Duration = Duration::from_secs(5);
// Frames thrown away after opening so the webcam's auto-exposure can settle.
const WARMUP_FRAMES: usize = 15;
// Move this fraction of the way toward the target each sample, so changes are gradual.
const SMOOTHING: f32 = 0.5;

fn target_brightness(luma: f32) -> f32 {
    let t = ((luma - DARK_LUMA) / (BRIGHT_LUMA - DARK_LUMA)).clamp(0.0, 1.0);
    MIN_BRIGHTNESS + t * (MAX_BRIGHTNESS - MIN_BRIGHTNESS)
}

/// Starts the stream, measures average luma, stops it again (so the camera light turns off between samples).
fn sample_luma(cam: &mut Camera) -> Result<f32, nokhwa::NokhwaError> {
    cam.open_stream()?;
    for _ in 0..WARMUP_FRAMES {
        cam.frame()?;
    }
    let img = cam.frame()?.decode_image::<LumaFormat>()?;
    cam.stop_stream()?;
    let px = img.as_raw();
    Ok(px.iter().map(|&p| p as u64).sum::<u64>() as f32 / px.len().max(1) as f32)
}

fn powershell(script: &str) -> Command {
    let mut c = Command::new("powershell");
    // Old Windows PowerShell 5.1 setups may not enable TLS 1.2, which GitHub requires.
    let script = format!("[Net.ServicePointManager]::SecurityProtocol = 'Tls12'; {script}");
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// If GitHub has a newer build, runs the installer, which replaces and restarts this exe.
fn check_for_update() {
    let Some(mine) = BUILD_SHA else { return };
    let url = format!("https://github.com/{REPO}/releases/download/latest/version.txt");
    let Ok(out) = powershell(&format!("(Invoke-RestMethod '{url}').Trim()")).output() else { return };
    let latest = String::from_utf8_lossy(&out.stdout).trim().to_string();
    // Only a 40-char sha counts, so a network error page never triggers an update.
    if latest.len() == 40 && latest != mine {
        println!("Updating {mine} -> {latest}");
        let install = format!("irm https://raw.githubusercontent.com/{REPO}/HEAD/install.ps1 | iex");
        let _ = powershell(&install).spawn();
    }
}

fn main() {
    nokhwa::nokhwa_initialize(|ok| {
        if !ok {
            eprintln!("Camera access denied. Enable it in Settings > Privacy > Camera.");
        }
    });

    let displays: Vec<_> = brightness_devices().filter_map(Result::ok).collect();
    if displays.is_empty() {
        eprintln!("No display with controllable brightness found (desktop monitors need DDC/CI enabled).");
        return;
    }
    let mut current = displays[0].get().unwrap_or(50) as f32;
    println!("Controlling {} display(s), starting at {current:.0}%", displays.len());

    // One Camera for the whole run: nokhwa 0.10's MSMF backend crashes when a Camera is dropped.
    // Format None = camera default; "highest frame rate" made frame() hang on an HP webcam.
    let format = RequestedFormat::new::<LumaFormat>(RequestedFormatType::None);
    let mut cam = match Camera::new(CameraIndex::Index(0), format) {
        Ok(c) => c,
        Err(e) => return eprintln!("No usable camera: {e}"),
    };

    for n in 0u32.. {
        if n % UPDATE_EVERY_SAMPLES == 0 {
            check_for_update();
        }
        match sample_luma(&mut cam) {
            Ok(luma) => {
                let target = target_brightness(luma);
                current += (target - current) * SMOOTHING;
                let pct = current.round() as u32;
                for d in &displays {
                    if let Err(e) = d.set(pct) {
                        eprintln!("Failed to set brightness: {e}");
                    }
                }
                println!("luma {luma:5.1} -> target {target:3.0}% -> set {pct}%");
            }
            // Camera may be busy (e.g. in a video call); just try again next time.
            Err(e) => eprintln!("Camera read failed: {e}"),
        }
        thread::sleep(SAMPLE_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_light_to_brightness() {
        assert_eq!(target_brightness(0.0), MIN_BRIGHTNESS);
        assert_eq!(target_brightness(255.0), MAX_BRIGHTNESS);
        let mid = target_brightness((DARK_LUMA + BRIGHT_LUMA) / 2.0);
        assert!((mid - (MIN_BRIGHTNESS + MAX_BRIGHTNESS) / 2.0).abs() < 0.01);
    }
}
