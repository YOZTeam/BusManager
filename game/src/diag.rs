//! Diagnostics for testing on real computers:
//! * `gpu-report.txt`: graphics card, driver, API and how smooth the game ran,
//! * `balance-log.csv`: one line per game day (income, costs, profit ...) so the pace of the
//!   economy can be tuned from real play sessions.
//!
//! Both files are plain text in the BusManager config folder. Nothing is sent anywhere.

use bevy::{prelude::*, render::renderer::RenderAdapterInfo};
use std::{io::Write, path::PathBuf};

use crate::{fleet::Fleet, ops::GameClock, save::Session, settings::Settings, Economy, Lines};

/// How many frames are kept for the statistics (about the last half minute at 60 fps).
const KEEP: usize = 2000;

#[derive(Resource, Default)]
pub struct GpuInfo {
    pub name: String,
    pub backend: String,
    pub kind: String,
    pub driver: String,
    pub frames: Vec<f32>,
    since_report: f32,
}

impl GpuInfo {
    /// Short text for the Options screen.
    pub fn summary(&self) -> String {
        if self.name.is_empty() {
            "Graphics card not detected yet".to_string()
        } else {
            format!("{} · {}", self.name, self.backend)
        }
    }

    pub fn stats(&self) -> Stats {
        stats(&self.frames)
    }
}

#[derive(Debug, PartialEq)]
pub struct Stats {
    pub frames: usize,
    pub avg_fps: f32,
    /// Average of the slowest 1% of the frames, as frames per second.
    pub low_fps: f32,
    pub worst_ms: f32,
    pub over_33ms: usize,
}

/// Frame times are in seconds.
pub fn stats(frames: &[f32]) -> Stats {
    if frames.is_empty() {
        return Stats {
            frames: 0,
            avg_fps: 0.0,
            low_fps: 0.0,
            worst_ms: 0.0,
            over_33ms: 0,
        };
    }
    let total: f32 = frames.iter().sum();
    let mut sorted = frames.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let n = (frames.len() / 100).max(1);
    let slow: f32 = sorted[..n].iter().sum::<f32>() / n as f32;
    Stats {
        frames: frames.len(),
        avg_fps: frames.len() as f32 / total.max(1e-6),
        low_fps: 1.0 / slow.max(1e-6),
        worst_ms: sorted[0] * 1000.0,
        over_33ms: frames.iter().filter(|f| **f > 0.033).count(),
    }
}

fn dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("BusManager"))
}

pub fn report_path() -> Option<PathBuf> {
    dir().map(|d| d.join("gpu-report.txt"))
}

/// Reads the adapter once it exists and records every frame's duration.
pub fn collect(
    time: Res<Time<Real>>,
    adapter: Option<Res<RenderAdapterInfo>>,
    mut info: ResMut<GpuInfo>,
) {
    if info.name.is_empty() {
        if let Some(a) = adapter {
            info.name = a.name.clone();
            info.backend = format!("{:?}", a.backend);
            info.kind = format!("{:?}", a.device_type);
            info.driver = format!("{} {}", a.driver, a.driver_info).trim().to_string();
        }
    }
    let dt = time.delta_secs();
    if dt > 0.0 && dt < 5.0 {
        info.frames.push(dt);
        if info.frames.len() > KEEP {
            let extra = info.frames.len() - KEEP;
            info.frames.drain(..extra);
        }
    }
    info.since_report += dt;
}

/// The text of the report.
pub fn report_text(info: &GpuInfo, settings: &Settings, window: Option<(u32, u32)>) -> String {
    let s = info.stats();
    let api = match settings.graphics_api {
        0 => "Automatic",
        1 => "Vulkan",
        2 => "DirectX 12",
        _ => "other",
    };
    format!(
        "Bus Manager {} graphics report\n\
         system: {} {}\n\
         graphics card: {}\n\
         type: {}\n\
         api: {}\n\
         driver: {}\n\
         graphics api setting: {} · vsync {} · fullscreen {} · interface size {:.0}%\n\
         window: {}\n\
         \n\
         last {} frames:\n\
         average: {:.1} fps\n\
         slowest 1%: {:.1} fps\n\
         worst frame: {:.1} ms\n\
         frames slower than 33 ms: {}\n",
        crate::VERSION,
        std::env::consts::OS,
        std::env::consts::ARCH,
        info.name,
        info.kind,
        info.backend,
        info.driver,
        api,
        if settings.vsync { "on" } else { "off" },
        if settings.fullscreen { "on" } else { "off" },
        settings.ui_scale * 100.0,
        window.map_or("unknown".to_string(), |(w, h)| format!("{w}x{h}")),
        s.frames,
        s.avg_fps,
        s.low_fps,
        s.worst_ms,
        s.over_33ms,
    )
}

pub fn write_report(
    info: &GpuInfo,
    settings: &Settings,
    window: Option<(u32, u32)>,
) -> Result<PathBuf, String> {
    let path = report_path().ok_or("No config folder")?;
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    std::fs::write(&path, report_text(info, settings, window)).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Refreshes the report every minute while the game runs, so it is there even after a crash.
pub fn auto_report(mut info: ResMut<GpuInfo>, settings: Res<Settings>, windows: Query<&Window>) {
    if info.since_report < 60.0 || info.name.is_empty() {
        return;
    }
    info.since_report = 0.0;
    let win = windows
        .single()
        .ok()
        .map(|w| (w.physical_width(), w.physical_height()));
    let _ = write_report(&info, &settings, win);
}

// --- Balance log ------------------------------------------------------------------------

const HEADER: &str =
    "version,mode,day,money,income,running_costs,profit,passengers,buses,lines,fps_avg,fps_low\n";

/// One CSV line from the day's numbers.
#[allow(clippy::too_many_arguments)]
pub fn balance_line(
    version: &str,
    mode: &str,
    day: u64,
    money: f64,
    income: f64,
    costs: f64,
    passengers: u64,
    buses: usize,
    lines: usize,
    s: &Stats,
) -> String {
    format!(
        "{version},{mode},{day},{money:.0},{income:.0},{costs:.0},{:.0},{passengers},{buses},{lines},{:.0},{:.0}\n",
        income - costs,
        s.avg_fps,
        s.low_fps
    )
}

/// Adds a line to `balance-log.csv` whenever a game day ends.
#[allow(clippy::too_many_arguments)]
pub fn log_day(
    clock: Res<GameClock>,
    eco: Res<Economy>,
    fleet: Res<Fleet>,
    lines: Res<Lines>,
    session: Res<Session>,
    info: Res<GpuInfo>,
    mut last: Local<Option<(u64, f64, f64, u64)>>,
) {
    let day = clock.day();
    let Some((d0, inc0, cost0, board0)) = *last else {
        *last = Some((day, eco.income, eco.costs, eco.boarded));
        return;
    };
    if day == d0 {
        return;
    }
    // A loaded game jumps back to an earlier day: just start counting again.
    if day < d0 || eco.income < inc0 {
        *last = Some((day, eco.income, eco.costs, eco.boarded));
        return;
    }
    let line = balance_line(
        crate::VERSION,
        &format!("{:?}", session.mode),
        d0,
        eco.money,
        eco.income - inc0,
        eco.costs - cost0,
        eco.boarded.saturating_sub(board0),
        fleet.buses.len(),
        lines.0.len(),
        &info.stats(),
    );
    *last = Some((day, eco.income, eco.costs, eco.boarded));
    if let Some(path) = dir().map(|d| d.join("balance-log.csv")) {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let new = !path.exists();
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            if new {
                let _ = f.write_all(HEADER.as_bytes());
            }
            let _ = f.write_all(line.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_of_a_steady_60_fps() {
        let s = stats(&vec![1.0 / 60.0; 600]);
        assert!((s.avg_fps - 60.0).abs() < 0.1);
        assert!((s.low_fps - 60.0).abs() < 0.1);
        assert_eq!(s.over_33ms, 0);
    }

    #[test]
    fn stutter_shows_in_the_low_percentile() {
        let mut f = vec![0.016; 990];
        f.extend(vec![0.2; 10]);
        let s = stats(&f);
        assert!(s.avg_fps > 50.0);
        assert!(s.low_fps < 10.0);
        assert_eq!(s.over_33ms, 10);
        assert!((s.worst_ms - 200.0).abs() < 0.1);
    }

    #[test]
    fn no_frames_is_not_a_crash() {
        assert_eq!(stats(&[]).frames, 0);
    }

    #[test]
    fn balance_line_matches_the_header() {
        let s = stats(&[0.016; 10]);
        let line = balance_line("0.4.0", "Realistic", 3, 5000.0, 900.0, 400.0, 321, 4, 2, &s);
        assert_eq!(
            line.trim_end().split(',').count(),
            HEADER.trim_end().split(',').count()
        );
        assert!(line.starts_with("0.4.0,Realistic,3,5000,900,400,500,321,4,2,"));
    }

    #[test]
    fn report_mentions_the_card() {
        let info = GpuInfo {
            name: "Test GPU".into(),
            backend: "Vulkan".into(),
            ..default()
        };
        let t = report_text(&info, &Settings::default(), Some((1280, 720)));
        assert!(t.contains("Test GPU") && t.contains("1280x720") && t.contains("Vulkan"));
    }
}
