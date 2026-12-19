//! Auto-brightness: samples ambient light from the webcam and adjusts screen brightness.
//! Run with `cargo run` to see a console with readings. Ctrl+C to stop.
// Release builds (the installed exe) run in the background without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use brightness::blocking::{Brightness, brightness_devices};
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr::null_mut;
use std::sync::mpsc;
use std::{thread, time::Duration};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Capture::Frames::MediaFrameSourceKind;
use windows::Media::Capture::{
    MediaCapture, MediaCaptureInitializationSettings, MediaCaptureMemoryPreference, MediaCaptureSharingMode,
    StreamingCaptureMode,
};
use windows::Media::MediaProperties::MediaEncodingSubtypes;
use windows::Storage::Streams::{Buffer, DataReader};
use windows::Win32::Foundation::{E_FAIL, ERROR_TIMEOUT};
use windows::core::Error;

const REPO: &str = "Sapfire151/AutoBrightWin10";
// Set by the GitHub release workflow; local builds have none and never self-update.
const BUILD_SHA: Option<&str> = option_env!("GIT_SHA");
const UPDATE_EVERY: Duration = Duration::from_secs(3600);

// Calibration: camera average luma (0-255) that counts as "dark room" / "bright room".
// Watch the printed `luma` values in your darkest and brightest conditions and adjust these.
const DARK_LUMA: f32 = 30.0;
const BRIGHT_LUMA: f32 = 170.0;
const MIN_BRIGHTNESS: f32 = 10.0;
const MAX_BRIGHTNESS: f32 = 100.0;
const SAMPLE_EVERY: Duration = Duration::from_secs(5);
// Frames thrown away after opening so the webcam's auto-exposure can settle.
const WARMUP_FRAMES: usize = 15;
const FRAME_TIMEOUT: Duration = Duration::from_secs(5);
// Move this fraction of the way toward the target each sample: 80% in one step, ~96% in two.
const SMOOTHING: f32 = 0.8;

const WM_HOTKEY: u32 = 0x0312;
const MOD_ALT: u32 = 0x1;
const MOD_NOREPEAT: u32 = 0x4000;

#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterHotKey(hwnd: *mut c_void, id: i32, mods: u32, vk: u32) -> i32;
    fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
    fn GetMessageW(msg: *mut c_void, hwnd: *mut c_void, min: u32, max: u32) -> i32;
}

/// Blocks until Alt+A. The hotkey is only held while paused, so apps keep Alt+A the rest of the time.
fn wait_for_alt_a() {
    let mut msg = [0u64; 8]; // room for a Win32 MSG (48 bytes on x64)
    unsafe {
        if RegisterHotKey(null_mut(), 1, MOD_ALT | MOD_NOREPEAT, b'A' as u32) == 0 {
            eprintln!("Alt+A is taken by another app; auto-brightness stays paused until restart.");
        }
        GetMessageW(msg.as_mut_ptr().cast(), null_mut(), WM_HOTKEY, WM_HOTKEY);
        UnregisterHotKey(null_mut(), 1);
    }
}

fn target_brightness(luma: f32) -> f32 {
    let t = ((luma - DARK_LUMA) / (BRIGHT_LUMA - DARK_LUMA)).clamp(0.0, 1.0);
    MIN_BRIGHTNESS + t * (MAX_BRIGHTNESS - MIN_BRIGHTNESS)
}

fn open_camera() -> windows::core::Result<MediaCapture> {
    let settings = MediaCaptureInitializationSettings::new()?;
    // Shared, so video calls can open the camera at any time, even in the middle of a sample.
    settings.SetSharingMode(MediaCaptureSharingMode::SharedReadOnly)?;
    settings.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
    settings.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
    let capture = MediaCapture::new()?;
    capture.InitializeWithSettingsAsync(&settings)?.get()?;
    Ok(capture)
}

/// Starts the stream, measures average luma, stops it again (so the camera light turns off between samples).
fn sample_luma(capture: &MediaCapture) -> windows::core::Result<f32> {
    // Skip infrared (Windows Hello) and depth sources.
    let source = capture
        .FrameSources()?
        .into_iter()
        .filter_map(|kv| kv.Value().ok())
        .find(|s| s.Info().and_then(|i| i.SourceKind()) == Ok(MediaFrameSourceKind::Color))
        .ok_or_else(|| Error::new(E_FAIL, "no color camera found"))?;
    let reader = capture.CreateFrameReaderWithSubtypeAsync(&source, &MediaEncodingSubtypes::Nv12()?)?.get()?;
    let (tx, rx) = mpsc::channel();
    reader.FrameArrived(&TypedEventHandler::new(move |_, _| {
        let _ = tx.send(());
        Ok(())
    }))?;
    reader.StartAsync()?.get()?;
    for _ in 0..=WARMUP_FRAMES {
        rx.recv_timeout(FRAME_TIMEOUT).map_err(|_| Error::from(ERROR_TIMEOUT))?;
    }
    let frame = reader.TryAcquireLatestFrame()?.VideoMediaFrame()?.SoftwareBitmap()?;
    reader.StopAsync()?.get()?;

    let gray = SoftwareBitmap::Convert(&frame, BitmapPixelFormat::Gray8)?;
    let buf = Buffer::Create((gray.PixelWidth()? * gray.PixelHeight()?) as u32)?;
    gray.CopyToBuffer(&buf)?;
    let mut px = vec![0u8; buf.Length()? as usize];
    DataReader::FromBuffer(&buf)?.ReadBytes(&mut px)?;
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
    // Own thread, so updates still arrive while paused or waiting for the display.
    thread::spawn(|| {
        loop {
            check_for_update();
            thread::sleep(UPDATE_EVERY);
        }
    });

    // Right after sign-in the display may not be ready yet, so wait for it instead of quitting.
    let displays = loop {
        let found: Vec<_> = brightness_devices().filter_map(Result::ok).collect();
        if !found.is_empty() {
            break found;
        }
        eprintln!("No display with controllable brightness found (desktop monitors need DDC/CI enabled).");
        thread::sleep(SAMPLE_EVERY);
    };
    let mut seen = displays[0].get().ok(); // what the display last reported
    let mut current = seen.unwrap_or(50) as f32;
    let mut last_pct = current as u32; // what we last asked for
    println!("Controlling {} display(s), starting at {current:.0}%", displays.len());

    // Kept open between samples: reopening it each time leaks handles inside Windows.
    let mut camera = None;
    loop {
        // Differs from both what we set and what was read back (rounding, slow DDC/CI) => user changed it.
        if let (Some(s), Ok(now)) = (seen, displays[0].get()) {
            if now != s && now != last_pct {
                println!("Brightness changed by hand ({s}% -> {now}%); paused, press Alt+A to resume.");
                wait_for_alt_a();
                let now = displays[0].get().unwrap_or(now);
                println!("Resumed at {now}%");
                (seen, current, last_pct) = (Some(now), now as f32, now);
            }
        }
        let opened = camera.take().map_or_else(open_camera, Ok);
        match opened.and_then(|c| Ok((sample_luma(&c)?, c))) {
            Ok((luma, c)) => {
                camera = Some(c);
                let target = target_brightness(luma);
                current += (target - current) * SMOOTHING;
                let pct = current.round() as u32;
                // DDC/CI writes are slow (tens of ms per monitor); skip them when nothing changed.
                if pct != last_pct {
                    for d in &displays {
                        if let Err(e) = d.set(pct) {
                            eprintln!("Failed to set brightness: {e}");
                        }
                    }
                    last_pct = pct;
                    seen = displays[0].get().ok().or(Some(pct));
                }
                println!("luma {luma:5.1} -> target {target:3.0}% -> set {pct}%");
            }
            // Camera may be missing, not ready yet, or blocked in Settings > Privacy > Camera; reopen it next time.
            Err(e) => eprintln!("Camera read failed: {e}"),
        }
        thread::sleep(SAMPLE_EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a real camera: `cargo test -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn reads_camera_repeatedly() {
        let camera = open_camera().unwrap();
        for _ in 0..10 {
            let luma = sample_luma(&camera).unwrap();
            println!("luma {luma:.1}");
            assert!((0.0..=255.0).contains(&luma));
        }
    }

    #[test]
    fn maps_light_to_brightness() {
        assert_eq!(target_brightness(0.0), MIN_BRIGHTNESS);
        assert_eq!(target_brightness(255.0), MAX_BRIGHTNESS);
        let mid = target_brightness((DARK_LUMA + BRIGHT_LUMA) / 2.0);
        assert!((mid - (MIN_BRIGHTNESS + MAX_BRIGHTNESS) / 2.0).abs() < 0.01);
    }
}
