//! Crash reporting.
//!
//! When the game panics, the panic hook writes a report (what went wrong, the version, the system, the
//! graphics card, the game state) to a file and starts the game again in a second, tiny mode
//! (`busmanager --crash-report <file>`): a window made without the game engine (so a graphics crash
//! cannot stop it) that shows exactly what would be sent, and lets the player choose
//! **Send and close**, **Send and restart** or **Close without sending**. Nothing is sent without that choice.

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{channel, Receiver},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use eframe::egui;
use serde::{Deserialize, Serialize};

/// The report address: `BUSMANAGER_CRASH_URL`, or the counter service next to the website.
pub fn url() -> String {
    std::env::var("BUSMANAGER_CRASH_URL")
        .unwrap_or_else(|_| format!("{}/crash", crate::counter::default_url()))
}

const GITHUB_ISSUES: &str =
    "https://github.com/YOZTeam/BusManager/issues/new?template=bug_report.yml";
/// What the service accepts (bytes of JSON).
const MAX_BODY: usize = 90_000;

static CONTEXT: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static REPORTING: AtomicBool = AtomicBool::new(false);

/// Remembers a fact for the next crash report ("Graphics card", "City", ...).
pub fn set_context(key: &str, value: impl Into<String>) {
    let value = value.into();
    if let Ok(mut c) = CONTEXT.lock() {
        match c.iter_mut().find(|(k, _)| k == key) {
            Some(e) => e.1 = value,
            None => c.push((key.to_string(), value)),
        }
    }
}

fn context() -> Vec<(String, String)> {
    CONTEXT.lock().map(|c| c.clone()).unwrap_or_default()
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Report {
    pub id: String,
    pub time: u64,
    pub version: String,
    pub os: String,
    pub context: Vec<(String, String)>,
    pub message: String,
    pub location: String,
    pub thread: String,
    pub backtrace: String,
    /// Written by the player in the window.
    #[serde(default)]
    pub comment: String,
    /// The process that crashed (the window closes it when it is still hanging around).
    #[serde(default)]
    pub parent: u32,
}

impl Report {
    /// The text the player sees and that is sent.
    pub fn render(&self) -> String {
        let mut s = format!(
            "Bus Manager {}\nSystem: {}\nReport: {}\n",
            self.version, self.os, self.id
        );
        for (k, v) in &self.context {
            s += &format!("{k}: {v}\n");
        }
        s += &format!(
            "\nError: {}\nWhere: {}\nThread: {}\n\nBacktrace:\n{}\n",
            self.message, self.location, self.thread, self.backtrace
        );
        if !self.comment.trim().is_empty() {
            s += &format!("\nWhat the player was doing:\n{}\n", self.comment.trim());
        }
        s
    }

    /// The JSON sent to the service; the backtrace is cut when the whole thing is too long.
    pub fn payload(&self) -> String {
        let mut r = self.clone();
        loop {
            let body = serde_json::json!({
                "id": r.id, "version": r.version, "os": r.os, "message": r.message,
                "location": r.location, "comment": r.comment.chars().take(2000).collect::<String>(),
                "text": r.render(),
            })
            .to_string();
            if body.len() <= MAX_BODY || r.backtrace.len() < 200 {
                return body;
            }
            let keep = r.backtrace.len() / 2;
            r.backtrace = r.backtrace.chars().take(keep).collect::<String>() + "\n... (cut)";
        }
    }
}

/// Removes what identifies the player from a text: the user's folder and name.
pub fn scrub(text: &str) -> String {
    let mut out = text.to_string();
    let mut names: Vec<String> = Vec::new();
    if let Some(h) = dirs::home_dir() {
        if let Some(h) = h.to_str() {
            names.push(h.to_string());
            names.push(h.replace('\\', "/"));
        }
    }
    for n in names.iter().filter(|n| n.len() > 3) {
        out = out.replace(n.as_str(), "~");
    }
    for var in ["USERNAME", "USER"] {
        if let Ok(u) = std::env::var(var) {
            if u.len() > 2 {
                out = out.replace(&u, "<user>");
            }
        }
    }
    out
}

/// Panics on threads the game started for downloads are handled where they happen (an error message);
/// every other thread (the main one, Bevy's task pools) means the game cannot go on.
pub fn is_fatal_thread(name: Option<&str>) -> bool {
    name.is_some()
}

fn os_description() -> String {
    let base = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    #[cfg(target_os = "linux")]
    {
        if let Ok(s) = std::fs::read_to_string("/etc/os-release") {
            if let Some(l) = s.lines().find(|l| l.starts_with("PRETTY_NAME=")) {
                return format!(
                    "{} ({base})",
                    l.trim_start_matches("PRETTY_NAME=").trim_matches('"')
                );
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(o) = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
        {
            return format!(
                "macOS {} ({base})",
                String::from_utf8_lossy(&o.stdout).trim()
            );
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        if let Ok(o) = std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .creation_flags(0x0800_0000)
            .output()
        {
            let v = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if !v.is_empty() {
                return format!("{v} ({base})");
            }
        }
    }
    base
}

fn new_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "{:08x}",
        (nanos as u64) ^ ((std::process::id() as u64) << 20)
    )[..8]
        .to_string()
}

pub fn crash_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("BusManager").join("crashes"))
}

/// Builds the report of a panic.
fn build_report(info: &std::panic::PanicHookInfo<'_>, version: &str) -> Report {
    let message = if let Some(s) = info.payload().downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    };
    let location = info
        .location()
        .map(|l| {
            format!(
                "{}:{}:{}",
                l.file().replace('\\', "/"),
                l.line(),
                l.column()
            )
        })
        .unwrap_or_default();
    let thread = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_string();
    Report {
        id: new_id(),
        time: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        version: version.to_string(),
        os: os_description(),
        context: context(),
        message: scrub(&message),
        location: scrub(&location),
        thread,
        backtrace: scrub(&std::backtrace::Backtrace::force_capture().to_string()),
        comment: String::new(),
        parent: std::process::id(),
    }
}

/// Keeps the facts of the next crash report up to date while the game runs.
pub struct CrashPlugin;

impl bevy::prelude::Plugin for CrashPlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        app.add_systems(bevy::prelude::Update, track);
    }
}

fn track(
    time: bevy::prelude::Res<bevy::prelude::Time<bevy::prelude::Real>>,
    state: bevy::prelude::Res<bevy::prelude::State<crate::AppState>>,
    session: Option<bevy::prelude::Res<crate::save::Session>>,
    clock: Option<bevy::prelude::Res<crate::ops::GameClock>>,
    settings: bevy::prelude::Res<crate::settings::Settings>,
    gpu: bevy::prelude::Res<crate::diag::GpuInfo>,
    mut next: bevy::prelude::Local<f32>,
) {
    let now = time.elapsed_secs();
    if now < *next {
        return;
    }
    *next = now + 2.0;
    set_context("Screen", format!("{:?}", state.get()));
    set_context("Running for", format!("{} s", now as u64));
    set_context(
        "Graphics card",
        if gpu.name.is_empty() {
            "not detected yet".into()
        } else {
            format!(
                "{} ({}, {}, driver {})",
                gpu.name, gpu.kind, gpu.backend, gpu.driver
            )
        },
    );
    set_context(
        "Settings",
        format!(
            "quality {}, graphics API {}, fullscreen {}, vsync {}, interface {}%, language {}, channel {}",
            settings.quality,
            settings.graphics_api,
            settings.fullscreen,
            settings.vsync,
            settings.ui_percent(),
            settings.language,
            if settings.beta_channel() { "beta" } else { "stable" },
        ),
    );
    if *state.get() == crate::AppState::Playing {
        if let Some(s) = session {
            set_context(
                "Game",
                format!(
                    "{:?} mode, city {}, {} extra tiles",
                    s.mode,
                    crate::net::short_name(&s.place),
                    s.tiles.len()
                ),
            );
        }
        if let Some(c) = clock {
            set_context("Game time", format!("{:.1} game days", c.abs / 86_400.0));
        }
    }
}

/// Installed first thing in `main`: keeps the old `crash.log`, and for a fatal panic opens the report window.
pub fn install_hook(version: &'static str) {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default_hook(info);
        let name = std::thread::current().name().map(|s| s.to_string());
        // Our own helper threads have no name: they report their failure themselves.
        if !is_fatal_thread(name.as_deref()) || REPORTING.swap(true, Ordering::SeqCst) {
            return;
        }
        let report = build_report(info, version);
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
        {
            let _ = std::fs::write(
                dir.join("crash.log"),
                format!("Bus Manager {version} crashed:\n{info}\n"),
            );
        }
        let Some(path) = save_report(&report) else {
            return;
        };
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe)
                .arg("--crash-report")
                .arg(&path)
                .spawn();
        }
        // The window takes over; do not leave a frozen game behind.
        if name.as_deref() != Some("main") {
            std::thread::sleep(Duration::from_millis(300));
            std::process::exit(101);
        }
    }));
}

fn save_report(r: &Report) -> Option<PathBuf> {
    let dir = crash_dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    // keep the 20 newest
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).collect();
        files.sort();
        for old in files.iter().take(files.len().saturating_sub(19)) {
            let _ = std::fs::remove_file(old);
        }
    }
    let path = dir.join(format!("crash-{}-{}.json", r.time, r.id));
    std::fs::write(&path, serde_json::to_string_pretty(r).ok()?).ok()?;
    Some(path)
}

/// `busmanager --crash-report <file>`: shows the window. Returns when the player has chosen.
pub fn run_reporter(path: &Path) {
    let Some(report) = std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Report>(&s).ok())
    else {
        return;
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([700.0, 640.0])
            .with_min_inner_size([560.0, 480.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Bus Manager has crashed",
        options,
        Box::new(move |cc| {
            let mut style = (*cc.egui_ctx.style()).clone();
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            cc.egui_ctx.set_style(style);
            Ok(Box::new(Window::new(report)))
        }),
    );
}

#[derive(PartialEq, Clone, Copy)]
enum After {
    Close,
    Restart,
}

enum Stage {
    Asking,
    Sending(After),
    Failed(String, After),
}

struct Window {
    report: Report,
    stage: Stage,
    rx: Option<Receiver<Result<(), String>>>,
    copied: bool,
}

impl Window {
    fn new(report: Report) -> Self {
        Self {
            report,
            stage: Stage::Asking,
            rx: None,
            copied: false,
        }
    }

    fn send(&mut self, after: After, ctx: &egui::Context) {
        let body = self.report.payload();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.stage = Stage::Sending(after);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = post(&url(), &body);
            let _ = tx.send(r);
            ctx.request_repaint();
        });
    }

    /// Ends the window: closes the crashed game when it is still around, and starts a new one on request.
    fn finish(&self, after: After, ctx: &egui::Context) {
        kill_parent(self.report.parent);
        if after == After::Restart {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).spawn();
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

fn post(url: &str, body: &str) -> Result<(), String> {
    crate::debug::sent(format!("POST {url} (crash report, {} bytes)", body.len()));
    ureq::post(url)
        .timeout(Duration::from_secs(20))
        .set("Content-Type", "application/json")
        .send_string(body)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The crashed process should be gone; if its window is still hanging, end it.
fn kill_parent(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .creation_flags(0x0800_0000)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status();
    }
}

impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.rx {
            if let Ok(result) = rx.try_recv() {
                self.rx = None;
                let after = match self.stage {
                    Stage::Sending(a) => a,
                    _ => After::Close,
                };
                match result {
                    Ok(()) => self.finish(after, ctx),
                    Err(e) => self.stage = Stage::Failed(e, after),
                }
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading(egui::RichText::new("Bus Manager has crashed").size(24.0));
            ui.label(
                "Sorry! You can send a report so we can fix the cause. Below is everything that would be sent: \
                 the error, the game and system versions, your graphics card and a few game settings. \
                 It contains no name, no save file and no files from your computer. Nothing is sent unless you choose to.",
            );
            ui.label(egui::RichText::new("What were you doing when it happened? (optional)").strong());
            let sending = matches!(self.stage, Stage::Sending(_));
            ui.add_enabled(
                !sending,
                egui::TextEdit::multiline(&mut self.report.comment)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.label(egui::RichText::new("The report").strong());
            let text = self.report.render();
            let height = (ui.available_height() - 90.0).max(120.0);
            egui::ScrollArea::vertical()
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut text.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
            ui.separator();
            match &self.stage {
                Stage::Asking => {
                    ui.horizontal(|ui| {
                        if ui.add(big("Send and close")).clicked() {
                            self.send(After::Close, ctx);
                        }
                        if ui.add(big("Send and restart")).clicked() {
                            self.send(After::Restart, ctx);
                        }
                        if ui.add(big("Close without sending")).clicked() {
                            self.finish(After::Close, ctx);
                        }
                    });
                }
                Stage::Sending(_) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Sending the report ...");
                    });
                }
                Stage::Failed(err, after) => {
                    let after = *after;
                    ui.colored_label(
                        egui::Color32::from_rgb(255, 120, 100),
                        format!("The report could not be sent ({err})."),
                    );
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Try again").clicked() {
                            self.send(after, ctx);
                        }
                        if ui.button(if self.copied { "Copied" } else { "Copy the report" }).clicked() {
                            ctx.copy_text(self.report.render());
                            self.copied = true;
                        }
                        if ui.button("Open a GitHub issue").clicked() {
                            let _ = open_url(GITHUB_ISSUES);
                        }
                        if ui.button("Close anyway").clicked() {
                            self.finish(after, ctx);
                        }
                    });
                    ui.label("Copy the report and paste it into the GitHub issue, or send it on Discord.");
                }
            }
        });
    }
}

fn big(label: &str) -> egui::Button<'_> {
    egui::Button::new(label).min_size(egui::vec2(150.0, 32.0))
}

fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Report {
        Report {
            id: "ab12cd34".into(),
            time: 1,
            version: "0.4.27".into(),
            os: "linux x86_64".into(),
            context: vec![("Graphics card".into(), "GTX 1650 SUPER".into())],
            message: "index out of bounds".into(),
            location: "game/src/depot.rs:10:5".into(),
            thread: "main".into(),
            backtrace: "0: foo\n1: bar".into(),
            comment: String::new(),
            parent: 1,
        }
    }

    #[test]
    fn the_text_has_everything_that_is_sent() {
        let t = sample().render();
        for part in [
            "0.4.27",
            "GTX 1650 SUPER",
            "index out of bounds",
            "depot.rs:10",
            "0: foo",
        ] {
            assert!(t.contains(part), "{part}");
        }
        assert!(!t.contains("What the player was doing"));
        let mut r = sample();
        r.comment = "I clicked Buses".into();
        assert!(r.render().contains("I clicked Buses"));
    }

    #[test]
    fn a_report_survives_the_file() {
        let r = sample();
        let back: Report = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(r, back);
    }

    #[test]
    fn a_long_backtrace_is_cut_to_fit_the_limit() {
        let mut r = sample();
        r.backtrace = "frame\n".repeat(50_000);
        let body = r.payload();
        assert!(body.len() <= MAX_BODY);
        assert!(body.contains("index out of bounds"));
        assert!(body.contains("(cut)"));
    }

    #[test]
    fn the_home_folder_and_user_name_are_removed() {
        if let Some(h) = dirs::home_dir().and_then(|h| h.to_str().map(String::from)) {
            if h.len() > 3 {
                let t = scrub(&format!("at {h}/.cargo/registry/x.rs"));
                assert!(!t.contains(&h), "{t}");
                assert!(t.contains("~/.cargo"));
            }
        }
    }

    #[test]
    fn only_named_engine_threads_are_fatal() {
        assert!(!is_fatal_thread(None));
        assert!(is_fatal_thread(Some("main")));
        assert!(is_fatal_thread(Some("Async Compute Task Pool (0)")));
    }

    #[test]
    fn context_is_kept_and_replaced() {
        set_context("City", "Paris");
        set_context("City", "Rome");
        let c = context();
        assert_eq!(c.iter().filter(|(k, _)| k == "City").count(), 1);
        assert!(c.contains(&("City".to_string(), "Rome".to_string())));
    }
}
