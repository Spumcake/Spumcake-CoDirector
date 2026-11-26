//! The session's own trial: `spumcake --trial SCRIPT OUT` replays a script of real input on the real screen,
//! through a virtual pointer and keyboard in /dev/uinput, so it reaches the window as a person's does: through
//! the kernel, the compositor and winit. It saves the window's own screenshots, every frame's time, the input
//! it sent, and a report of each step into OUT.
//!
//! A script has one step a line, and `#` starts a comment. A place is a widget's name in quotes, the same
//! name the frame's tests find it by, optionally with a role, `menu:"Help"`, `tab:"Timeline"`,
//! `button:"Help"`, with `~` for a name containing the text, and with `.left`, `.right`, `.top` or `.bottom`
//! for the middle of that edge, and `@DX,DY` to move from there in points, as `"Canvas".right@1,0` is in the
//! right dock's resize grip; or `X Y` in the window's points.
//!
//!   wait SECONDS
//!   move PLACE
//!   click PLACE | doubleclick PLACE | rightclick PLACE
//!   drag PLACE DX DY SECONDS [HZ]   press, move by (DX, DY) points at 60 events a second or HZ, release
//!   hover PLACE DX DY SECONDS [HZ]  the same without pressing
//!   keys CHORD …                 chords such as ctrl+k, alt+f, escape, h
//!   type TEXT
//!   scroll PLACE TICKS           turns the wheel over a place, down for positive ticks
//!   reveal "NAME" PLACE          turns the wheel over a place until the named widget is within 300 points of it
//!   expect PLACE                 fails unless the place is shown
//!   shot NAME                    saves the window as OUT/NAME.png
//!   answer PATH | cancel         the next file dialog's answer, given in its place: dialogs reach the owner's
//!                                screen through the desktop's portal, and a trial never drives them
//!   crash                        ends the program at once, as a crash would, with nothing saved
//!
//! It never presses unless the window has focus and reports the pointer where the step aims. It starts only
//! after two minutes without input, and stops as soon as anyone else uses the computer: when the idle clock
//! is younger than its own last input. A watchdog closes the program if the trial overruns.

use crate::egui;
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{Monitor, PrimaryWindow};
use bevy::winit::{EventLoopProxyWrapper, WinitUserEvent};
use bevy_egui::{EguiContexts, EguiFullOutput, EguiPostUpdateSet, EguiPrimaryContextPass, PrimaryEguiContext};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The answer the trial gives the next file dialog, in its place.
pub static ANSWER: Mutex<Option<Option<PathBuf>>> = Mutex::new(None);
/// Whether a trial is running, so the app takes dialog answers from it.
pub static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The app is closing by itself, as a trial's Quit closes it; and the trial has written its report.
static EXITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static FINISHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Called as the app exits: a trial still running finishes its report first, for up to four seconds.
pub fn app_exiting() {
    use std::sync::atomic::Ordering::SeqCst;
    if !ACTIVE.load(SeqCst) {
        return;
    }
    EXITING.store(true, SeqCst);
    let until = Instant::now() + Duration::from_secs(4);
    while !FINISHED.load(SeqCst) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
}

const HZ: f64 = 60.0;
const FRAME_MS: f64 = 1000.0 / 60.0;
/// Seconds the trial stays still after continuous input, to measure the work left.
const QUIET: f64 = 1.5;
/// Milliseconds a drag holds still after its press.
const HOLD_MS: u64 = 120;

/// What the window shows the trial, and what the trial asks of it.
#[derive(Default)]
struct Seen {
    focused: bool,
    /// The pointer in the window, in physical pixels.
    cursor: Option<[f32; 2]>,
    pixels_per_point: f32,
    screen: [u32; 2],
    /// Counts frames, so the trial can wait for a new one.
    frame: u64,
    /// Asked for, then filled by the next frame's accessibility tree.
    want_nodes: bool,
    nodes: Option<Vec<Node>>,
    shot: Option<PathBuf>,
    done: bool,
}

#[derive(Clone, Debug)]
struct Node {
    label: String,
    role: String,
    /// In the window's points.
    rect: egui::Rect,
}

type Shared = Arc<Mutex<Seen>>;

#[derive(Resource, Clone)]
struct Trial {
    script: PathBuf,
    out: PathBuf,
    seen: Shared,
}

/// Seconds without input before the trial may take the screen.
const IDLE_BEFORE: u64 = 120;

/// The machine's idle clock, from GNOME's idle monitor.
fn idle_ms() -> Option<u64> {
    let out = std::process::Command::new("gdbus")
        .args(["call", "--session", "--dest", "org.gnome.Mutter.IdleMonitor", "--object-path", "/org/gnome/Mutter/IdleMonitor/Core", "--method", "org.gnome.Mutter.IdleMonitor.GetIdletime"])
        .output()
        .ok()?;
    // "(uint64 12345,)": the number is the last word before the comma.
    String::from_utf8_lossy(&out.stdout).split(',').next()?.split_whitespace().last()?.parse().ok()
}

/// When a trial last sent input, kept between trials: an idle clock as old as that input means nobody has
/// used the computer since, so the next trial may follow at once.
fn last_input_file() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("spumcake-trial-last-input")
}

/// Refuses to start while someone is using the computer. Called before the window opens.
pub fn may_start() -> Result<(), String> {
    let since_trial = std::fs::read_to_string(last_input_file()).ok().and_then(|t| t.trim().parse::<f64>().ok()).map(|t| (wall() - t) * 1000.0);
    match idle_ms() {
        Some(ms) if ms >= IDLE_BEFORE * 1000 => Ok(()),
        Some(ms) if since_trial.is_some_and(|since| ms as f64 + 2000.0 >= since) => Ok(()),
        Some(ms) => Err(format!("Not starting: the computer was used {} s ago; a trial needs {IDLE_BEFORE} s without input.", ms / 1000)),
        None => Err("Not starting: GNOME's idle monitor did not answer, so the trial cannot tell whether someone is using the computer.".into()),
    }
}

pub fn add(app: &mut App, script: PathBuf, out: PathBuf) {
    ACTIVE.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = std::fs::create_dir_all(&out);
    let trial = Trial { script, out, seen: Arc::new(Mutex::new(Seen { pixels_per_point: 1.0, ..default() })) };
    app.insert_resource(trial)
        .add_systems(Startup, start)
        .add_systems(EguiPrimaryContextPass, observe)
        .add_systems(PostUpdate, collect.after(EguiPostUpdateSet::EndPass).before(EguiPostUpdateSet::ProcessOutput));
}

type Wake = Arc<dyn Fn() + Send + Sync>;

fn start(trial: Res<Trial>, proxy: Res<EventLoopProxyWrapper>) {
    let proxy = (**proxy).clone();
    let wake: Wake = Arc::new(move || {
        let _ = proxy.send_event(WinitUserEvent::WakeUp);
    });
    let script = std::fs::read_to_string(&trial.script).unwrap_or_default();
    // The watchdog: the trial's own time, plus a minute, then the program closes whatever happens.
    let limit = Duration::from_secs_f64(60.0 + planned_seconds(&script));
    {
        let seen = trial.seen.clone();
        let wake = wake.clone();
        std::thread::spawn(move || {
            std::thread::sleep(limit);
            eprintln!("trial: overran {} s; closing", limit.as_secs());
            seen.lock().unwrap().done = true;
            wake();
            std::thread::sleep(Duration::from_secs(5));
            std::process::exit(3);
        });
    }
    let (seen, out) = (trial.seen.clone(), trial.out.clone());
    std::thread::spawn(move || {
        let mut runner = Runner::new(seen.clone(), out, wake.clone());
        let result = runner.run(&script);
        runner.finish(result);
        seen.lock().unwrap().done = true;
        wake();
    });
}

/// Each frame: what the window shows the trial, and the screenshots and the exit it asks for.
fn observe(
    mut contexts: EguiContexts,
    trial: Res<Trial>,
    windows: Query<&Window, With<PrimaryWindow>>,
    monitors: Query<&Monitor>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let mut seen = trial.seen.lock().unwrap();
    seen.frame += 1;
    if let Ok(window) = windows.single() {
        seen.focused = window.focused;
        seen.cursor = window.physical_cursor_position().map(|p| [p.x, p.y]);
    }
    // The virtual pointer spans every screen, so its positions are this screen's only when there is one.
    // Wayland names no primary monitor.
    let all: Vec<&Monitor> = monitors.iter().collect();
    seen.screen = match all.as_slice() {
        [monitor] => [monitor.physical_width, monitor.physical_height],
        _ => [0, 0],
    };
    seen.pixels_per_point = ctx.pixels_per_point();
    // The tree is built only while the trial looks for a widget, so timed steps measure the app alone.
    if seen.want_nodes {
        ctx.enable_accesskit();
    }
    if let Some(path) = seen.shot.take() {
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
    if seen.done {
        exit.write(AppExit::Success);
    }
    Ok(())
}

/// After egui's pass: the widgets' names, roles and places, when the trial asked for them.
fn collect(trial: Res<Trial>, mut outputs: Query<(&EguiFullOutput, &mut bevy_egui::EguiContext), With<PrimaryEguiContext>>) {
    let mut seen = trial.seen.lock().unwrap();
    if !seen.want_nodes {
        return;
    }
    let Ok((output, mut context)) = outputs.single_mut() else { return };
    let Some(update) = output.0.as_ref().and_then(|o| o.platform_output.accesskit_update.as_ref()) else { return };
    let nodes = update
        .nodes
        .iter()
        // A label's text runs repeat its text for selection; the label is the widget.
        .filter(|(_, node)| node.role() != bevy_egui::egui::accesskit::Role::TextRun)
        .filter_map(|(_, node)| {
            // egui keeps a Label's text as its value, and kittest finds it by either.
            let label = node.label().or(node.value())?.to_string();
            let b = node.bounds()?;
            let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            Some(Node { label, role: format!("{:?}", node.role()), rect })
        })
        .collect();
    seen.nodes = Some(nodes);
    seen.want_nodes = false;
    context.get_mut().disable_accesskit();
}

/// The seconds a script plans to take, for the watchdog.
fn planned_seconds(script: &str) -> f64 {
    script
        .lines()
        .filter_map(|line| {
            let words = words(line).ok()?;
            Some(match words.first()?.as_str() {
                "wait" => words.get(1)?.parse::<f64>().ok()?,
                "drag" | "hover" => {
                    let (_, used) = place(&words[1..]).ok()?;
                    words.get(1 + used + 2)?.parse::<f64>().ok()? + 2.0
                }
                _ => 3.0,
            })
        })
        .sum()
}

/// A line's words; a quoted part is one word, with its quotes kept so places can tell names from numbers.
fn words(line: &str) -> Result<Vec<String>, String> {
    let line = line.split_once(" #").map(|(a, _)| a).unwrap_or(line);
    let line = line.trim();
    if line.starts_with('#') {
        return Ok(Vec::new());
    }
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if quoted {
        return Err("an unclosed quote".into());
    }
    if !word.is_empty() {
        words.push(word);
    }
    Ok(words)
}

#[derive(Clone, Debug)]
enum Place {
    Point(egui::Pos2),
    Named { role: Option<String>, name: String, contains: bool, edge: Option<String>, offset: egui::Vec2 },
}

impl std::fmt::Display for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Place::Point(p) => write!(f, "({}, {})", p.x, p.y),
            Place::Named { role, name, contains, edge, offset } => write!(
                f,
                "{}{}\"{name}\"{}{}",
                role.as_ref().map(|r| format!("{r}:")).unwrap_or_default(),
                if *contains { "~" } else { "" },
                edge.as_ref().map(|e| format!(".{e}")).unwrap_or_default(),
                if *offset == egui::Vec2::ZERO { String::new() } else { format!("@{},{}", offset.x, offset.y) }
            ),
        }
    }
}

/// Reads a place from the start of `words`, returning it and how many words it took.
fn place(words: &[String]) -> Result<(Place, usize), String> {
    let first = words.first().ok_or("a place is missing")?;
    if let Some(at) = first.find('"') {
        let (head, quoted) = first.split_at(at);
        let (role, contains) = match head.strip_suffix('~') {
            Some(role) => (role, true),
            None => (head, false),
        };
        let role = role.strip_suffix(':').filter(|r| !r.is_empty()).map(|r| {
            match r {
                "menu" => "MenuItem",
                "tab" => "Tab",
                "button" => "Button",
                "label" => "Label",
                other => other,
            }
            .to_string()
        });
        let close = quoted.rfind('"').unwrap_or(0);
        let name = quoted[1..close.max(1)].to_string();
        let (edge, offset) = match quoted[close + 1..].split_once('@') {
            Some((edge, offset)) => (edge, Some(offset)),
            None => (&quoted[close + 1..], None),
        };
        let edge = match edge {
            "" => None,
            e @ (".left" | ".right" | ".top" | ".bottom") => Some(e[1..].to_string()),
            other => return Err(format!("\"{other}\" is not an edge")),
        };
        let offset = match offset {
            None => egui::Vec2::ZERO,
            Some(text) => {
                let (x, y) = text.split_once(',').ok_or(format!("\"@{text}\" is not an offset"))?;
                let n = |v: &str| v.parse::<f32>().map_err(|_| format!("\"@{text}\" is not an offset"));
                egui::vec2(n(x)?, n(y)?)
            }
        };
        return Ok((Place::Named { role, name, contains, edge, offset }, 1));
    }
    let x: f32 = first.parse().map_err(|_| format!("\"{first}\" is not a place"))?;
    let y: f32 = words.get(1).ok_or("a place's y is missing")?.parse().map_err(|_| "a place's y is not a number".to_string())?;
    Ok((Place::Point(egui::pos2(x, y)), 2))
}

fn number(words: &[String], n: usize) -> Result<f64, String> {
    words.get(n).ok_or("a number is missing")?.parse().map_err(|_| format!("\"{}\" is not a number", words[n]))
}

// The virtual devices.

const UI_SET_EVBIT: libc::c_ulong = 0x40045564;
const UI_SET_KEYBIT: libc::c_ulong = 0x40045565;
const UI_SET_RELBIT: libc::c_ulong = 0x40045566;
const UI_SET_ABSBIT: libc::c_ulong = 0x40045567;
const UI_DEV_SETUP: libc::c_ulong = 0x405C5503;
const UI_ABS_SETUP: libc::c_ulong = 0x401C5504;
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const UI_DEV_DESTROY: libc::c_ulong = 0x5502;
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_MIDDLE: u16 = 0x112;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const REL_WHEEL: u16 = 8;
const REL_WHEEL_HI_RES: u16 = 11;
const ABS_X: u16 = 0;
const ABS_Y: u16 = 1;
const RANGE: i32 = 32767;
const KEY_LEFTSHIFT: u16 = 42;

/// Linux key codes for the names chords use.
fn key_code(name: &str) -> Option<u16> {
    let named = [
        ("esc", 1), ("escape", 1), ("tab", 15), ("enter", 28), ("space", 57), ("backspace", 14), ("delete", 111),
        ("ctrl", 29), ("shift", 42), ("alt", 56), ("comma", 51), ("minus", 12), ("equal", 13), ("period", 52),
        ("slash", 53), ("up", 103), ("down", 108), ("left", 105), ("right", 106), ("home", 102), ("end", 107),
        ("pageup", 104), ("pagedown", 109),
    ];
    if let Some((_, code)) = named.iter().find(|(n, _)| *n == name) {
        return Some(*code);
    }
    if let Some(n) = name.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
        return [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88].get(n.checked_sub(1)?).copied();
    }
    let mut chars = name.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    let rows: [(&str, u16); 4] = [("1234567890", 2), ("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)];
    rows.iter().find_map(|(row, first)| row.find(c).map(|i| first + i as u16))
}

/// The keys `type` presses for a character, with Shift when it needs it.
fn typed(c: char) -> Option<(bool, u16)> {
    let shifted = [('_', '-'), ('+', '='), ('<', ','), ('>', '.'), ('?', '/'), (':', ';'), ('"', '\''), ('!', '1'), ('@', '2'), ('#', '3'), ('%', '5'), ('&', '7'), ('*', '8'), ('(', '9'), (')', '0')];
    let plain = [(' ', "space"), ('-', "minus"), ('=', "equal"), (',', "comma"), ('.', "period"), ('/', "slash"), (';', "semicolon"), ('\'', "apostrophe")];
    if let Some((_, base)) = shifted.iter().find(|(s, _)| *s == c) {
        return typed(*base).map(|(_, code)| (true, code));
    }
    if let Some((_, name)) = plain.iter().find(|(p, _)| *p == c) {
        return match *name {
            "semicolon" => Some((false, 39)),
            "apostrophe" => Some((false, 40)),
            name => key_code(name).map(|code| (false, code)),
        };
    }
    if c.is_ascii_uppercase() {
        return key_code(&c.to_ascii_lowercase().to_string()).map(|code| (true, code));
    }
    key_code(&c.to_string()).map(|code| (false, code))
}

struct Device {
    fd: libc::c_int,
    held: Vec<u16>,
}

#[repr(C)]
struct InputEvent {
    sec: i64,
    usec: i64,
    kind: u16,
    code: u16,
    value: i32,
}

#[repr(C)]
struct AbsSetup {
    code: u16,
    _pad: u16,
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

#[repr(C)]
struct DevSetup {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
    name: [u8; 80],
    ff_effects_max: u32,
}

impl Device {
    /// A device with these keys or buttons, and an absolute pointer's axes or a wheel mouse's.
    fn new(name: &str, keys: &[u16], absolute: bool, wheel: bool) -> Result<Self, String> {
        let path = c"/dev/uinput";
        // SAFETY: plain system calls on a file descriptor this function owns, with structs laid out as uinput's.
        unsafe {
            let fd = libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_NONBLOCK);
            if fd < 0 {
                return Err(format!("cannot open /dev/uinput: {}", std::io::Error::last_os_error()));
            }
            libc::ioctl(fd, UI_SET_EVBIT, EV_KEY as libc::c_int);
            for key in keys {
                libc::ioctl(fd, UI_SET_KEYBIT, *key as libc::c_int);
            }
            if absolute {
                libc::ioctl(fd, UI_SET_EVBIT, EV_ABS as libc::c_int);
                for code in [ABS_X, ABS_Y] {
                    libc::ioctl(fd, UI_SET_ABSBIT, code as libc::c_int);
                    let setup = AbsSetup { code, _pad: 0, value: 0, minimum: 0, maximum: RANGE, fuzz: 0, flat: 0, resolution: 100 };
                    libc::ioctl(fd, UI_ABS_SETUP, &setup);
                }
            }
            if wheel {
                libc::ioctl(fd, UI_SET_EVBIT, EV_REL as libc::c_int);
                for code in [REL_X, REL_Y, REL_WHEEL, REL_WHEEL_HI_RES] {
                    libc::ioctl(fd, UI_SET_RELBIT, code as libc::c_int);
                }
            }
            let mut setup = DevSetup { bustype: 0x03, vendor: 0x1209, product: 0x5350, version: 1, name: [0; 80], ff_effects_max: 0 };
            setup.name[..name.len()].copy_from_slice(name.as_bytes());
            libc::ioctl(fd, UI_DEV_SETUP, &setup);
            if libc::ioctl(fd, UI_DEV_CREATE) < 0 {
                return Err(format!("cannot create the {name}: {}", std::io::Error::last_os_error()));
            }
            Ok(Device { fd, held: Vec::new() })
        }
    }

    fn emit(&self, kind: u16, code: u16, value: i32) {
        let event = InputEvent { sec: 0, usec: 0, kind, code, value };
        // SAFETY: writes one input_event from a live struct to the device this owns.
        unsafe {
            libc::write(self.fd, &event as *const InputEvent as *const libc::c_void, std::mem::size_of::<InputEvent>());
        }
    }

    fn sync(&self) {
        self.emit(EV_SYN, 0, 0);
    }

    fn key(&mut self, code: u16, down: bool) {
        self.emit(EV_KEY, code, down as i32);
        self.sync();
        if down {
            self.held.push(code);
        } else {
            self.held.retain(|k| *k != code);
        }
    }
}

impl Drop for Device {
    /// Releases anything still held, so a stopped trial never leaves a button or key down.
    fn drop(&mut self) {
        for code in std::mem::take(&mut self.held) {
            self.emit(EV_KEY, code, 0);
            self.sync();
        }
        std::thread::sleep(Duration::from_millis(300));
        // SAFETY: destroys and closes the device this owns.
        unsafe {
            libc::ioctl(self.fd, UI_DEV_DESTROY);
            libc::close(self.fd);
        }
    }
}

fn wall() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64()
}

/// A continuous-input step's times, for the report.
struct Timed {
    step: usize,
    line: String,
    start: f64,
    end: f64,
    /// When the press was sent, for a drag.
    press: Option<f64>,
}

struct Runner {
    seen: Shared,
    out: PathBuf,
    wake: Wake,
    pointer: Option<Device>,
    keyboard: Option<Device>,
    /// A wheel mouse that never moves; the pointer device puts the pointer where it scrolls.
    wheel: Option<Device>,
    /// Where the window's top-left is on the screen, in physical pixels.
    origin: egui::Vec2,
    last_sent: f64,
    events: Option<std::fs::File>,
    step: usize,
    report: Vec<String>,
    /// When each step began, for the frames the 3D view drew during it.
    began: Vec<f64>,
    timed: Vec<Timed>,
}

impl Runner {
    fn new(seen: Shared, out: PathBuf, wake: Wake) -> Self {
        let events = std::fs::File::create(out.join("events.jsonl")).ok();
        Runner { seen, out, wake, pointer: None, keyboard: None, wheel: None, origin: egui::Vec2::ZERO, last_sent: 0.0, events, step: 0, report: Vec::new(), began: Vec::new(), timed: Vec::new() }
    }

    fn log(&mut self, event: &str, extra: &str) {
        let line = format!(r#"{{"t":{:.6},"step":{},"event":"{event}"{extra}}}"#, wall(), self.step);
        if let Some(file) = &mut self.events {
            let _ = writeln!(file, "{line}");
        }
    }

    /// Waits for the window to show something, waking it each frame, for at most `seconds`.
    fn wait_for<T>(&self, seconds: f64, mut test: impl FnMut(&mut Seen) -> Option<T>) -> Option<T> {
        let until = Instant::now() + Duration::from_secs_f64(seconds);
        loop {
            if let Some(value) = test(&mut self.seen.lock().unwrap()) {
                return Some(value);
            }
            if Instant::now() > until {
                return None;
            }
            (self.wake)();
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    /// Keeps the trial's last input for the next trial's start, after every step, so a crash keeps it too.
    fn keep_last_input(&self) {
        if self.last_sent > 0.0 {
            let _ = std::fs::write(last_input_file(), format!("{:.3}", self.last_sent));
        }
    }

    /// Stops when someone else has used the computer since the trial's own last input.
    fn nobody_else(&self) -> Result<(), String> {
        let idle = idle_ms().ok_or("GNOME's idle monitor stopped answering")?;
        let since_ours = (wall() - self.last_sent) * 1000.0;
        if (idle as f64) + 2000.0 < since_ours {
            return Err(format!("someone used the computer {:.1} s ago; stopping", idle as f64 / 1000.0));
        }
        Ok(())
    }

    fn pointer_to(&mut self, screen: egui::Pos2) {
        let size = self.seen.lock().unwrap().screen;
        self.pointer_at(screen, size);
    }

    /// Moves the pointer, given the screen's size, touching nothing shared, for continuous input.
    fn pointer_at(&mut self, screen: egui::Pos2, size: [u32; 2]) {
        let pointer = self.pointer.as_ref().unwrap();
        let ax = (screen.x as f64 * RANGE as f64 / (size[0].max(2) - 1) as f64).round() as i32;
        let ay = (screen.y as f64 * RANGE as f64 / (size[1].max(2) - 1) as f64).round() as i32;
        pointer.emit(EV_ABS, ABS_X, ax.clamp(0, RANGE));
        pointer.emit(EV_ABS, ABS_Y, ay.clamp(0, RANGE));
        pointer.sync();
        self.last_sent = wall();
    }

    /// A place in the window's points.
    fn resolve(&mut self, place: &Place) -> Result<egui::Pos2, String> {
        match place {
            Place::Point(p) => Ok(*p),
            Place::Named { role, name, contains, edge, offset } => {
                self.seen.lock().unwrap().want_nodes = true;
                let nodes = self.wait_for(3.0, |s| s.nodes.take()).ok_or("the window did not report its widgets")?;
                let found: Vec<&Node> = nodes
                    .iter()
                    .filter(|n| if *contains { n.label.contains(name.as_str()) } else { n.label == *name })
                    .filter(|n| role.as_ref().is_none_or(|r| n.role == *r))
                    .filter(|n| n.rect.is_positive())
                    .collect();
                match found.as_slice() {
                    [one] => Ok(match edge.as_deref() {
                        Some("left") => one.rect.left_center(),
                        Some("right") => one.rect.right_center(),
                        Some("top") => one.rect.center_top(),
                        Some("bottom") => one.rect.center_bottom(),
                        _ => one.rect.center(),
                    } + *offset),
                    [] => Err(format!("no widget is named {place}")),
                    many => Err(format!("{} widgets are named {place}: {}", many.len(), many.iter().map(|n| n.role.as_str()).collect::<Vec<_>>().join(", "))),
                }
            }
        }
    }

    fn to_screen(&self, point: egui::Pos2) -> egui::Pos2 {
        let ppp = self.seen.lock().unwrap().pixels_per_point;
        egui::pos2(self.origin.x + point.x * ppp, self.origin.y + point.y * ppp)
    }

    /// Moves the pointer to a place and confirms the window has focus and sees it there, before any press.
    fn aim(&mut self, place: &Place) -> Result<(egui::Pos2, egui::Pos2), String> {
        let point = self.resolve(place)?;
        let screen = self.to_screen(point);
        self.pointer_to(screen);
        let want = [screen.x - self.origin.x, screen.y - self.origin.y];
        self.wait_for(1.0, |s| (s.focused && s.cursor.is_some_and(|c| (c[0] - want[0]).abs() <= 2.0 && (c[1] - want[1]).abs() <= 2.0)).then_some(()))
            .ok_or_else(|| format!("refusing to press: the window does not report focus and the pointer at {place}"))?;
        Ok((point, screen))
    }

    /// Puts the pointer over a place, for the wheel, confirming the window sees it there.
    fn over(&mut self, place: &Place) -> Result<egui::Pos2, String> {
        let (point, _) = self.aim(place)?;
        Ok(point)
    }

    /// One notch of the wheel: 1 scrolls up, -1 down.
    fn tick(&mut self, direction: i32) {
        let wheel = self.wheel.as_ref().unwrap();
        wheel.emit(EV_REL, REL_WHEEL, direction);
        wheel.emit(EV_REL, REL_WHEEL_HI_RES, direction * 120);
        wheel.sync();
        self.last_sent = wall();
        std::thread::sleep(Duration::from_millis(40));
    }

    fn press(&mut self, button: u16, down: bool) {
        self.pointer.as_mut().unwrap().key(button, down);
        self.last_sent = wall();
    }

    fn setup(&mut self) -> Result<(), String> {
        let keys: Vec<u16> = (1..=88).chain([102, 103, 104, 105, 106, 107, 108, 109, 111]).collect();
        // A middle button, as a real mouse has: without one, libinput emulates it and holds every press for
        // 50 ms to see whether the other button follows, so a press lands where the pointer has moved since.
        self.pointer = Some(Device::new("Spumcake trial pointer", &[BTN_LEFT, BTN_RIGHT, BTN_MIDDLE], true, false)?);
        self.keyboard = Some(Device::new("Spumcake trial keyboard", &keys, false, false)?);
        self.wheel = Some(Device::new("Spumcake trial wheel", &[BTN_LEFT, BTN_RIGHT, BTN_MIDDLE], false, true)?);
        std::thread::sleep(Duration::from_secs(1)); // Let the compositor find the devices.
        self.last_sent = wall();
        self.wait_for(15.0, |s| (s.screen[0] > 0).then_some(())).ok_or("the trial needs exactly one screen")?;
        self.wait_for(15.0, |s| s.focused.then_some(())).ok_or("the window never had focus")?;
        // Where the window is: put the pointer in the screen's middle and see where the window says it is.
        let size = self.seen.lock().unwrap().screen;
        let middle = egui::pos2(size[0] as f32 / 2.0, size[1] as f32 / 2.0);
        self.pointer_to(middle);
        let cursor = self.wait_for(2.0, |s| s.cursor).ok_or("the window does not see the pointer in the screen's middle")?;
        self.origin = egui::vec2(middle.x - cursor[0], middle.y - cursor[1]);
        self.log("origin", &format!(r#","x":{},"y":{}"#, self.origin.x, self.origin.y));
        Ok(())
    }

    fn run(&mut self, script: &str) -> Result<(), String> {
        // Every line is read before anything is pressed.
        let steps: Vec<(usize, String, Vec<String>)> = script
            .lines()
            .enumerate()
            .map(|(n, line)| words(line).map(|w| (n + 1, line.trim().to_string(), w)).map_err(|e| format!("line {}: {e}", n + 1)))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|(_, _, w)| !w.is_empty())
            .collect();
        self.setup()?;
        for (n, line, words) in steps {
            // The app closed by itself, as a Quit step closes it: what remains cannot run.
            if EXITING.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(format!("the app closed before line {n}"));
            }
            self.step = n;
            self.nobody_else()?;
            self.began.push(wall());
            let began = Instant::now();
            let result = self.step(&words);
            let ms = began.elapsed().as_secs_f64() * 1000.0;
            let mark = match &result {
                Ok(note) if note.is_empty() => format!("ok   {line}"),
                Ok(note) => format!("ok   {line}  · {note}"),
                Err(e) => format!("FAIL {line}  · {e}"),
            };
            println!("trial: {mark} ({ms:.0} ms)");
            self.report.push(mark);
            self.keep_last_input();
            if result.is_err() {
                let _ = self.step(&["shot".to_string(), format!("failed-line-{n}")]);
            }
            result.map_err(|e| format!("line {n}: {e}"))?;
        }
        Ok(())
    }

    fn step(&mut self, words: &[String]) -> Result<String, String> {
        let rest = &words[1..];
        match words[0].as_str() {
            "wait" => {
                let seconds = number(words, 1)?;
                let until = Instant::now() + Duration::from_secs_f64(seconds);
                while Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(100));
                    self.nobody_else()?;
                }
                Ok(String::new())
            }
            "move" => {
                let (place, _) = place(rest)?;
                let point = self.resolve(&place)?;
                let screen = self.to_screen(point);
                self.pointer_to(screen);
                std::thread::sleep(Duration::from_millis(150));
                Ok(String::new())
            }
            "click" | "doubleclick" | "rightclick" => {
                let (place, _) = place(rest)?;
                let (point, _) = self.aim(&place)?;
                let button = if words[0] == "rightclick" { BTN_RIGHT } else { BTN_LEFT };
                let times = if words[0] == "doubleclick" { 2 } else { 1 };
                for _ in 0..times {
                    self.press(button, true);
                    std::thread::sleep(Duration::from_millis(40));
                    self.press(button, false);
                    std::thread::sleep(Duration::from_millis(60));
                }
                self.log(&words[0], &format!(r#","x":{},"y":{}"#, point.x, point.y));
                std::thread::sleep(Duration::from_millis(250));
                Ok(format!("at {:.0}, {:.0}", point.x, point.y))
            }
            "drag" | "hover" => {
                let (place, used) = place(rest)?;
                let dx = number(rest, used)? as f32;
                let dy = number(rest, used + 1)? as f32;
                let seconds = number(rest, used + 2)?;
                let hz = if rest.len() > used + 3 { number(rest, used + 3)? } else { HZ };
                let pressing = words[0] == "drag";
                let (from, screen) = if pressing {
                    self.aim(&place)?
                } else {
                    let point = self.resolve(&place)?;
                    let screen = self.to_screen(point);
                    self.pointer_to(screen);
                    std::thread::sleep(Duration::from_millis(300));
                    (point, screen)
                };
                let ppp = self.seen.lock().unwrap().pixels_per_point;
                let pressed_at = wall();
                if pressing {
                    self.press(BTN_LEFT, true);
                    self.log("press", &format!(r#","x":{},"y":{}"#, from.x, from.y));
                    // Still a moment, as a hand is: the press reaches the window some 25 ms late, and egui takes
                    // a press and the moves after it in one frame as a press where the pointer ended.
                    std::thread::sleep(Duration::from_millis(HOLD_MS));
                }
                let start = wall();
                self.log("moving", "");
                let steps = (hz * seconds).round().max(1.0) as usize;
                let size = self.seen.lock().unwrap().screen;
                // Each move's time, kept in memory and logged after, so no write delays the next move.
                let mut moved = Vec::with_capacity(steps);
                let clock = Instant::now();
                for k in 1..=steps {
                    let u = k as f32 / steps as f32;
                    self.pointer_at(screen + egui::vec2(dx, dy) * ppp * u, size);
                    moved.push(wall());
                    let next = Duration::from_secs_f64(k as f64 / hz);
                    if let Some(rest) = next.checked_sub(clock.elapsed()) {
                        std::thread::sleep(rest);
                    }
                }
                if pressing {
                    self.press(BTN_LEFT, false);
                }
                let end = wall();
                self.log(if pressing { "release" } else { "still" }, "");
                for t in moved {
                    let line = format!(r#"{{"t":{t:.6},"step":{},"event":"move"}}"#, self.step);
                    if let Some(file) = &mut self.events {
                        let _ = writeln!(file, "{line}");
                    }
                }
                self.timed.push(Timed { step: self.step, line: words.join(" "), start, end, press: pressing.then_some(pressed_at) });
                // Still, and without waking the window, so the work left once input stops is the app's own.
                std::thread::sleep(Duration::from_secs_f64(QUIET));
                Ok(format!("{steps} moves in {:.2} s", end - start))
            }
            "keys" => {
                self.wait_for(1.0, |s| s.focused.then_some(())).ok_or("refusing to press keys: the window does not have focus")?;
                for chord in rest {
                    let codes: Vec<u16> = chord.to_lowercase().split('+').map(|k| key_code(k).ok_or(format!("no key is named \"{k}\""))).collect::<Result<_, _>>()?;
                    let keyboard = self.keyboard.as_mut().unwrap();
                    for code in &codes {
                        keyboard.key(*code, true);
                    }
                    std::thread::sleep(Duration::from_millis(30));
                    for code in codes.iter().rev() {
                        keyboard.key(*code, false);
                    }
                    self.last_sent = wall();
                    self.log("keys", &format!(r#","chord":"{chord}""#));
                    std::thread::sleep(Duration::from_millis(200));
                }
                Ok(String::new())
            }
            "type" => {
                self.wait_for(1.0, |s| s.focused.then_some(())).ok_or("refusing to type: the window does not have focus")?;
                let text = rest.join(" ");
                let text = text.trim_matches('"');
                for c in text.chars() {
                    let (shift, code) = typed(c).ok_or(format!("cannot type \"{c}\""))?;
                    let keyboard = self.keyboard.as_mut().unwrap();
                    if shift {
                        keyboard.key(KEY_LEFTSHIFT, true);
                    }
                    keyboard.key(code, true);
                    // Held a moment, as a key is typed, so the press and release never arrive as one.
                    std::thread::sleep(Duration::from_millis(8));
                    keyboard.key(code, false);
                    if shift {
                        keyboard.key(KEY_LEFTSHIFT, false);
                    }
                    self.last_sent = wall();
                    std::thread::sleep(Duration::from_millis(30));
                }
                self.log("type", "");
                std::thread::sleep(Duration::from_millis(200));
                Ok(String::new())
            }
            "scroll" => {
                let (place, used) = place(rest)?;
                let ticks = number(rest, used)? as i32;
                self.over(&place)?;
                for _ in 0..ticks.abs() {
                    self.tick(-ticks.signum());
                }
                std::thread::sleep(Duration::from_millis(300));
                Ok(String::new())
            }
            "reveal" => {
                let (target, used) = place(rest)?;
                let (over, _) = place(&rest[used..])?;
                let at = self.over(&over)?;
                for _ in 0..120 {
                    // Rows out of view are not drawn, so one not found yet lies further down.
                    match self.resolve(&target) {
                        Ok(point) if (point.y - at.y).abs() <= 300.0 => return Ok(format!("at y {:.0}", point.y)),
                        Ok(point) => self.tick(if point.y > at.y { -1 } else { 1 }),
                        Err(_) => self.tick(-1),
                    }
                    std::thread::sleep(Duration::from_millis(60));
                }
                Err(format!("{target} did not come within 300 points of {over}"))
            }
            "expect" => {
                let (place, _) = place(rest)?;
                let point = self.resolve(&place)?;
                Ok(format!("at {:.0}, {:.0}", point.x, point.y))
            }
            "shot" => {
                let name = rest.first().ok_or("a shot needs a name")?;
                let path = self.out.join(format!("{name}.png"));
                let _ = std::fs::remove_file(&path);
                self.seen.lock().unwrap().shot = Some(path.clone());
                // Saved by the render world a frame or two later.
                let mut last = 0;
                self.wait_for(5.0, |_| {
                    let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    let settled = size > 0 && size == last;
                    last = size;
                    settled.then_some(())
                })
                .ok_or("the screenshot was not saved")?;
                Ok(path.file_name().unwrap().to_string_lossy().into_owned())
            }
            "answer" => {
                let text = rest.join(" ");
                let answer = if text == "cancel" { None } else { Some(PathBuf::from(text.trim_matches('"'))) };
                *ANSWER.lock().unwrap() = Some(answer);
                Ok(String::new())
            }
            "crash" => {
                self.keep_last_input();
                std::process::abort();
            }
            other => Err(format!("no step is called \"{other}\"")),
        }
    }

    /// Writes the report: each step, and each continuous-input step's frame times from the frame log.
    fn finish(&mut self, result: Result<(), String>) {
        // Let the last frames land in the log, unless the app is closing.
        if !EXITING.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1500));
        }
        self.pointer = None;
        self.keyboard = None;
        self.wheel = None;
        self.keep_last_input();
        let frames = read_frames(&self.out.join("frames.jsonl"));
        let mut text = String::new();
        let verdict = match &result {
            Ok(()) => "passed".to_string(),
            Err(e) => format!("stopped: {e}"),
        };
        text.push_str(&format!("Trial {verdict}\n\n"));
        for (k, line) in self.report.iter().enumerate() {
            text.push_str(line);
            // The frames the 3D view drew from this step's start to the next's.
            let from = self.began.get(k).copied().unwrap_or(f64::MAX);
            let to = self.began.get(k + 1).copied().unwrap_or(f64::MAX);
            let drawn = frames.frames.iter().filter(|(at, _, d)| *d && *at >= from && *at < to).count();
            if drawn > 0 {
                text.push_str(&format!("  · the 3D view drew {drawn} frames"));
            }
            text.push('\n');
        }
        for t in &self.timed {
            text.push_str(&format!("\nline {}: {}\n{}\n", t.step, t.line, timing(&frames, t.start, t.end)));
            if let Some(sent) = t.press {
                text.push_str(&format!("{}\n", press_timing(&frames, sent)));
            }
        }
        let _ = std::fs::write(self.out.join("report.txt"), &text);
        println!("{text}");
        FINISHED.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

struct Frames {
    /// Each frame's start, the main world's time, and whether a 3D view drew.
    frames: Vec<(f64, f64, bool)>,
    presented: Vec<f64>,
    /// When presses reached the app.
    pressed: Vec<f64>,
}

/// A drag's start: how long its press took to reach the app, and how soon after a frame showed it.
fn press_timing(f: &Frames, sent: f64) -> String {
    let Some(arrived) = f.pressed.iter().copied().find(|t| *t >= sent - 0.001) else {
        return "  the press's arrival was not logged".into();
    };
    let shown = f.presented.iter().copied().find(|t| *t > arrived);
    format!(
        "  the press reached the app {:.0} ms after it was sent; a frame showing it was presented {} after it arrived",
        (arrived - sent) * 1000.0,
        shown.map(|s| format!("{:.0} ms", (s - arrived) * 1000.0)).unwrap_or("never".into())
    )
}

fn read_frames(path: &Path) -> Frames {
    let mut out = Frames { frames: Vec::new(), presented: Vec::new(), pressed: Vec::new() };
    let mut started = 0.0;
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let Ok(row) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if let Some(s) = row["started_wall"].as_f64() {
            started = s;
        } else if let Some(t) = row["presented"].as_f64() {
            out.presented.push(started + t);
        } else if let Some(t) = row["pressed"].as_f64() {
            out.pressed.push(started + t);
        } else if let (Some(at), Some(cpu)) = (row["at"].as_f64(), row["cpu_ms"].as_f64()) {
            out.frames.push((started + at, cpu, row["viewport_drawn"].as_bool().unwrap_or(false)));
        }
    }
    out
}

/// Frame times while input arrived continuously, and the work left once it stopped.
fn timing(f: &Frames, start: f64, end: f64) -> String {
    let during: Vec<&(f64, f64, bool)> = f.frames.iter().filter(|(at, _, _)| *at >= start && *at <= end).collect();
    let presented: Vec<f64> = f.presented.iter().copied().filter(|t| *t >= start && *t <= end).collect();
    let gaps: Vec<f64> = presented.windows(2).map(|w| (w[1] - w[0]) * 1000.0).collect();
    let mut cpu: Vec<f64> = during.iter().map(|(_, c, _)| *c).collect();
    cpu.sort_by(|a, b| a.total_cmp(b));
    let median = cpu.get(cpu.len() / 2).copied().unwrap_or(0.0);
    let worst = cpu.last().copied().unwrap_or(0.0);
    let over = cpu.iter().filter(|c| **c > FRAME_MS).count();
    let worst_gap = gaps.iter().copied().fold(0.0, f64::max);
    let late_gaps = gaps.iter().filter(|g| **g > FRAME_MS * 1.5).count();
    // The work left: the last frame begun in the still time after the input stopped.
    let after: Vec<&(f64, f64, bool)> = f.frames.iter().filter(|(at, _, _)| *at > end && *at < end + QUIET - 0.05).collect();
    let last = after.last().map(|(at, cpu, _)| at + cpu / 1000.0).unwrap_or(end);
    let drawn = during.iter().filter(|(_, _, d)| *d).count();
    format!(
        "  {} frames in {:.2} s; main world median {median:.1} ms, worst {worst:.1} ms, {over} over 16.7 ms; {} presented, worst gap {worst_gap:.1} ms, {late_gaps} gaps over 25 ms; 3D view drawn in {drawn}; {} frames after the input stopped, the last ending {:.0} ms after it",
        during.len(),
        end - start,
        presented.len(),
        after.len(),
        (last - end) * 1000.0
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(line: &str) -> Vec<String> {
        words(line).unwrap()
    }

    #[test]
    fn a_script_line_reads_as_words_and_places() {
        assert_eq!(w(r#"click menu:"Help"  # the menubar's"#), vec!["click", r#"menu:"Help""#]);
        assert_eq!(w(r#"  # only a comment"#), Vec::<String>::new());
        assert_eq!(w(r#"drag "Master timeline" 120 0 2"#), vec!["drag", r#""Master timeline""#, "120", "0", "2"]);
        let (p, used) = place(&w(r#"tab:"Timeline""#)).unwrap();
        assert!(matches!(p, Place::Named { role: Some(ref r), ref name, contains: false, edge: None, .. } if r == "Tab" && name == "Timeline") && used == 1);
        let (p, _) = place(&w(r#""Canvas".right@3,-1"#)).unwrap();
        assert!(matches!(p, Place::Named { ref name, edge: Some(ref e), offset, .. } if name == "Canvas" && e == "right" && offset == egui::vec2(3.0, -1.0)));
        assert!(place(&w(r#""Canvas".middle"#)).is_err());
        let (p, _) = place(&w(r#"~"Ctrl+Q""#)).unwrap();
        assert!(matches!(p, Place::Named { role: None, contains: true, .. }));
        let (p, used) = place(&w("640 480")).unwrap();
        assert!(matches!(p, Place::Point(at) if at == egui::pos2(640.0, 480.0)) && used == 2);
        assert!(words(r#"click "Help"#).is_err());
    }

    #[test]
    fn keys_and_text_map_to_linux_codes() {
        assert_eq!(key_code("ctrl"), Some(29));
        assert_eq!(key_code("k"), Some(37));
        assert_eq!(key_code("f12"), Some(88));
        assert_eq!(key_code("1"), Some(2));
        assert_eq!(typed('L'), Some((true, 38)));
        assert_eq!(typed('_'), Some((true, 12)));
        assert_eq!(typed(' '), Some((false, 57)));
    }

    #[test]
    fn the_watchdog_allows_for_every_step() {
        assert_eq!(planned_seconds("wait 2\ndrag 1 2 3 4 2\n# nothing\nclick 1 1"), 2.0 + 4.0 + 3.0);
    }
}
