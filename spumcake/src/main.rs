//! Spumcake for Desktop. Bevy owns the window, as milestone 1 of 0.2 chose; the frame, in egui alone, is
//! drawn with bevy_egui; documents, panels and side views register into it.
//!
//! spumcake [FOLDER …] [--windowed] [--status JSON] [--shots FOLDER] [--frames JSONL] [--trial SCRIPT OUT]
//!
//! `--status` keeps a file saying whether the window has focus and where the pointer is, for the session's
//! trial; `--shots` makes F12 save the window to that folder; `--frames` logs every frame's time, as
//! milestone 1's proof did, to line up with the trial's input; `--trial` runs the session's own trial, as
//! trial.rs says.

mod trial;

use spumcake::studio::{Dialog, Studio};
use spumcake::{egui, scene, viewport};

use bevy::math::CompassOctant;
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{PresentMode, PrimaryWindow, RawHandleWrapper, WindowResolution};
use bevy::winit::{UpdateMode, WinitSettings};
use bevy_egui::{EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, PrimaryEguiContext};
use std::path::PathBuf;
use std::io::Write;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Resource, Clone, Default)]
struct Args {
    folders: Vec<PathBuf>,
    windowed: bool,
    status: Option<PathBuf>,
    shots: Option<PathBuf>,
    frames: Option<PathBuf>,
    trial: Option<(PathBuf, PathBuf)>,
}

fn args() -> Args {
    let mut a = Args::default();
    let mut raw = std::env::args().skip(1);
    while let Some(arg) = raw.next() {
        match arg.as_str() {
            "--windowed" => a.windowed = true,
            "--status" => a.status = raw.next().map(PathBuf::from),
            "--shots" => a.shots = raw.next().map(PathBuf::from),
            "--frames" => a.frames = raw.next().map(PathBuf::from),
            "--trial" => a.trial = raw.next().zip(raw.next()).map(|(script, out)| (PathBuf::from(script), PathBuf::from(out))),
            other => a.folders.push(std::fs::canonicalize(other).unwrap_or_else(|_| PathBuf::from(other))),
        }
    }
    a
}

/// The app on the main thread: the studio, and what only the window has, such as its file dialogs.
struct Desktop {
    studio: Studio,
    about: bool,
    last_status: String,
    maximized: bool,
    /// A file dialog showing, and where its answer arrives.
    dialog: Option<(Dialog, std::sync::mpsc::Receiver<Option<PathBuf>>)>,
}

/// The studio on what the command line named: folders open as an untitled scene, a scene file as itself.
fn desktop(args: &Args) -> Desktop {
    let is_scene = |p: &PathBuf| p.extension().and_then(|e| e.to_str()) == Some(scene::file::EXTENSION);
    let folders: Vec<PathBuf> = args.folders.iter().filter(|p| !is_scene(p)).cloned().collect();
    let studio = Studio::starting(folders, args.folders.iter().find(|p| is_scene(p)).cloned());
    Desktop { studio, about: false, last_status: String::new(), maximized: !args.windowed, dialog: None }
}

/// Shows a file dialog through rfd, which asks the desktop's XDG portal for its file chooser, as VS Code and
/// Electron do, over the window, on a thread of its own; its answer, a path or none, wakes the window.
fn ask_for_path(dialog: &Dialog, parent: Option<&RawHandleWrapper>, wake: bevy::winit::EventLoopProxy<bevy::winit::WinitUserEvent>) -> std::sync::mpsc::Receiver<Option<PathBuf>> {
    let mut ask = rfd::FileDialog::new();
    if let Some(parent) = parent {
        // SAFETY: the handles are copied here, on the main thread, from the open window; the portal is given
        // the window's exported handle, so the dialog sits over it.
        ask = ask.set_parent(&unsafe { parent.get_handle() });
    }
    let scenes = |ask: rfd::FileDialog| ask.add_filter("Spumcake scenes", &[scene::file::EXTENSION]);
    let dialog = dialog.clone();
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let path = match dialog {
            Dialog::OpenFolder => ask.set_title("Open Folder").pick_folder(),
            Dialog::AddFolder => ask.set_title("Add Folder to Scene").pick_folder(),
            Dialog::SetLibrary => ask.set_title("Set Library Folder").pick_folder(),
            Dialog::OpenScene => scenes(ask.set_title("Open Scene")).pick_file(),
            Dialog::SaveSceneAs { offered } => {
                let ask = ask.set_title("Save Scene As").set_file_name(offered.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
                scenes(match offered.parent() {
                    Some(folder) => ask.set_directory(folder),
                    None => ask,
                })
                .save_file()
            }
        };
        let _ = send.send(path);
        let _ = wake.send_event(bevy::winit::WinitUserEvent::WakeUp);
    });
    receive
}

/// `--frames`: when each frame began and how long the main world took, whether a 3D view drew in it, and
/// when the render world finished each frame, which is the frame reaching the screen, as JSON lines.
#[derive(Resource)]
struct FrameLog {
    /// Lines go to a thread that writes them, so a slow disk never holds a frame up.
    lines: std::sync::mpsc::Sender<String>,
    epoch: Instant,
    began: f64,
    drawn: u64,
    presented: Presented,
    /// When presses reached the app this frame, to time a drag's start from its press's arrival.
    pressed: Vec<f64>,
}

fn record_presses(log: Option<ResMut<FrameLog>>, mut events: MessageReader<bevy::window::WindowEvent>) {
    let Some(mut log) = log else { return };
    let now = log.epoch.elapsed().as_secs_f64();
    for event in events.read() {
        if let bevy::window::WindowEvent::MouseButtonInput(m) = event
            && m.state == bevy::input::ButtonState::Pressed
        {
            log.pressed.push(now);
        }
    }
}

#[derive(Resource, Clone)]
struct Presented {
    epoch: Instant,
    times: Arc<Mutex<Vec<f64>>>,
    /// When the render world began each frame, so its own time shows beside the frame's.
    began: Arc<Mutex<Vec<f64>>>,
}

fn record_presented(presented: Res<Presented>) {
    presented.times.lock().unwrap().push(presented.epoch.elapsed().as_secs_f64());
}

fn record_render_began(presented: Res<Presented>) {
    presented.began.lock().unwrap().push(presented.epoch.elapsed().as_secs_f64());
}

/// Keeps frames at least half the display's refresh apart. Mailbox never waits for the display, and egui asks
/// for frames for as long as the pointer moves, so without this a drag drew hundreds a second; at twice the
/// refresh, every refresh still gets a new frame.
fn cap_frames(mut last: Local<Option<Instant>>, monitors: Query<&bevy::window::Monitor>) {
    let hz = monitors.iter().filter_map(|m| m.refresh_rate_millihertz).max().map(|mhz| mhz as f64 / 1000.0).unwrap_or(60.0);
    let gap = Duration::from_secs_f64(0.5 / hz.max(30.0));
    if let Some(at) = *last
        && let Some(rest) = gap.checked_sub(at.elapsed())
    {
        std::thread::sleep(rest);
    }
    *last = Some(Instant::now());
}

fn begin_frame(log: Option<ResMut<FrameLog>>) {
    if let Some(mut log) = log {
        log.began = log.epoch.elapsed().as_secs_f64();
    }
}

fn end_frame(log: Option<ResMut<FrameLog>>, sets: NonSend<viewport::Sets>) {
    let Some(mut log) = log else { return };
    let log = &mut *log;
    let cpu_ms = (log.epoch.elapsed().as_secs_f64() - log.began) * 1000.0;
    let drawn: u64 = sets.list.iter().map(|s| s.borrow().drawn).sum();
    let mut text = format!("{{\"at\":{:.6},\"cpu_ms\":{cpu_ms:.3},\"viewport_drawn\":{}}}\n", log.began, drawn != log.drawn);
    log.drawn = drawn;
    for t in log.presented.times.lock().unwrap().drain(..) {
        text.push_str(&format!("{{\"presented\":{t:.6}}}\n"));
    }
    for t in log.presented.began.lock().unwrap().drain(..) {
        text.push_str(&format!("{{\"render_began\":{t:.6}}}\n"));
    }
    for t in log.pressed.drain(..) {
        text.push_str(&format!("{{\"pressed\":{t:.6}}}\n"));
    }
    let _ = log.lines.send(text);
}

fn main() {
    let mut args = args();
    if let Some((_, out)) = &args.trial {
        if let Err(why) = trial::may_start() {
            eprintln!("{why}");
            std::process::exit(2);
        }
        let _ = std::fs::create_dir_all(out);
        args.frames = Some(out.join("frames.jsonl"));
    }
    let desktop = desktop(&args);
    let mut app = App::new();
    app.add_plugins(
            DefaultPlugins
                .set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() })
                .set(WindowPlugin {
                    // Closing the window asks first when anything is unsaved, so the app decides when it closes.
                    close_when_requested: false,
                    primary_window: Some(Window {
                        title: "Spumcake for Desktop".into(),
                        // Mailbox never waits for the display, so a frame the compositor holds back is replaced
                        // by the next; under FIFO, frames waited two refreshes several times a second. Where it
                        // is missing, Bevy falls back to Immediate, then FIFO.
                        present_mode: PresentMode::Mailbox,
                        // The menubar carries the title and the window's controls, as the reference shows.
                        decorations: false,
                        resolution: WindowResolution::new(1600, 900),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(EguiPlugin::default())
        .add_plugins(viewport::ViewportPlugin)
        // Draw only on input, as a desktop app should.
        .insert_resource(WinitSettings {
            focused_mode: UpdateMode::reactive(Duration::from_secs(3600)),
            unfocused_mode: UpdateMode::reactive_low_power(Duration::from_secs(3600)),
        })
        .insert_resource(args.clone())
        .insert_non_send(desktop)
        .add_systems(Startup, setup)
        .add_systems(First, cap_frames)
        .add_systems(EguiPrimaryContextPass, ui)
        .add_systems(Last, closed_cleanly);
    if let Some(path) = &args.frames {
        let epoch = Instant::now();
        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
        let mut file = std::fs::File::create(path).expect("the frame log");
        let _ = writeln!(file, r#"{{"started_wall":{wall:.6}}}"#);
        let (lines, written) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            for text in written {
                let _ = file.write_all(text.as_bytes());
            }
        });
        let presented = Presented { epoch, times: Default::default(), began: Default::default() };
        app.insert_resource(FrameLog { lines, epoch, began: 0.0, drawn: 0, presented: presented.clone(), pressed: Vec::new() })
            .add_systems(First, (begin_frame.after(cap_frames), record_presses))
            .add_systems(Last, end_frame);
        app.sub_app_mut(bevy::render::RenderApp)
            .insert_resource(presented)
            .add_systems(bevy::render::Render, (record_render_began.in_set(bevy::render::RenderSystems::ExtractCommands), record_presented.in_set(bevy::render::RenderSystems::Cleanup)));
    }
    if let Some((script, out)) = args.trial.clone() {
        trial::add(&mut app, script, out);
    }
    app.run();
}

fn setup(mut commands: Commands, mut egui_settings: ResMut<EguiGlobalSettings>, mut windows: Query<&mut Window, With<PrimaryWindow>>, args: Res<Args>) {
    egui_settings.auto_create_primary_context = false;
    commands.spawn((Camera2d, Camera { order: 1, clear_color: ClearColorConfig::Custom(Color::srgb_u8(0x1E, 0x1E, 0x1E)), ..default() }, PrimaryEguiContext));
    if !args.windowed && let Ok(mut window) = windows.single_mut() {
        window.set_maximized(true);
    }
}

/// However the app exits, by Quit or by a trial ending, it closes cleanly, so its next start sees no crash.
fn closed_cleanly(mut exits: MessageReader<AppExit>, mut app: NonSendMut<Desktop>) {
    if exits.read().count() > 0 {
        app.studio.shutdown();
        trial::app_exiting();
    }
}

#[allow(clippy::too_many_arguments)]
fn ui(
    mut contexts: EguiContexts,
    mut app: NonSendMut<Desktop>,
    mut sets: NonSendMut<viewport::Sets>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    handles: Query<&RawHandleWrapper, With<PrimaryWindow>>,
    mut exit: MessageWriter<AppExit>,
    mut closing: MessageReader<bevy::window::WindowCloseRequested>,
    mut commands: Commands,
    args: Res<Args>,
    proxy: Res<bevy::winit::EventLoopProxyWrapper>,
    mut shots: Local<u32>,
) -> Result {
    let ctx = contexts.ctx_mut()?.clone();
    let app = &mut *app;
    // The window's close button, or the desktop closing it, quits as File › Quit does.
    if closing.read().count() > 0 {
        app.studio.quit();
    }
    // A file dialog's answer.
    if let Some((dialog, receive)) = &app.dialog
        && let Ok(path) = receive.try_recv()
    {
        let dialog = dialog.clone();
        app.dialog = None;
        app.studio.answer(dialog, path);
    }
    let out = app.studio.show(&ctx);
    if app.dialog.is_none()
        && let Some(dialog) = app.studio.dialog.take()
    {
        if trial::ACTIVE.load(std::sync::atomic::Ordering::SeqCst) {
            // A trial never drives the dialog, which reaches the owner's screen; it answers in its place.
            let answer = trial::ANSWER.lock().unwrap().take().flatten();
            app.studio.answer(dialog, answer);
        } else {
            let receive = ask_for_path(&dialog, handles.single().ok(), (**proxy).clone());
            app.dialog = Some((dialog, receive));
        }
    }
    // Sets the studio opened join the viewport; one whose clip closed is held by nothing else, and leaves it.
    sets.list.extend(app.studio.new_sets.drain(..));
    sets.list.retain(|s| Rc::strong_count(s) > 1);
    if app.studio.exit {
        exit.write(AppExit::Success);
    }
    let Ok(mut window) = windows.single_mut() else { return Ok(()) };
    let studio = &mut *app;

    for command in out {
        match command {
            "window.minimize" => window.set_minimized(true),
            "window.maximize" => {
                studio.maximized = !studio.maximized;
                window.set_maximized(studio.maximized);
            }
            "window.drag" => window.start_drag_move(),
            "help.about" => studio.about = true,
            _ => {}
        }
    }

    // About.
    if studio.about {
        let mut open = true;
        egui::Window::new("About Spumcake for Desktop").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(&ctx, |ui| {
            ui.label("Spumcake for Desktop 0.2");
            ui.label("An AI-native video authoring tool that realizes a film one scene at a time.");
        });
        studio.about = open && !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }

    // The window's edges resize it, as an undecorated window's must.
    if !studio.maximized && let Some(at) = ctx.pointer_hover_pos() {
        let r = ctx.viewport_rect();
        let edge = 5.0;
        let (w, e, n, s) = (at.x < r.left() + edge, at.x > r.right() - edge, at.y < r.top() + edge, at.y > r.bottom() - edge);
        let octant = match (n, s, w, e) {
            (true, _, true, _) => Some((CompassOctant::NorthWest, egui::CursorIcon::ResizeNorthWest)),
            (true, _, _, true) => Some((CompassOctant::NorthEast, egui::CursorIcon::ResizeNorthEast)),
            (_, true, true, _) => Some((CompassOctant::SouthWest, egui::CursorIcon::ResizeSouthWest)),
            (_, true, _, true) => Some((CompassOctant::SouthEast, egui::CursorIcon::ResizeSouthEast)),
            (true, ..) => Some((CompassOctant::North, egui::CursorIcon::ResizeNorth)),
            (_, true, ..) => Some((CompassOctant::South, egui::CursorIcon::ResizeSouth)),
            (_, _, true, _) => Some((CompassOctant::West, egui::CursorIcon::ResizeWest)),
            (_, _, _, true) => Some((CompassOctant::East, egui::CursorIcon::ResizeEast)),
            _ => None,
        };
        if let Some((octant, cursor)) = octant {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                window.start_drag_resize(octant);
            }
        }
    }

    // For the session's trial: focus and pointer, and F12 to save the window.
    if let Some(path) = &args.status {
        let pointer = window.physical_cursor_position().map(|p| format!("[{:.0},{:.0}]", p.x, p.y)).unwrap_or("null".into());
        let status = format!(r#"{{"focused":{},"pointer":{pointer}}}"#, window.focused);
        if studio.last_status != status {
            std::fs::write(path, &status).ok();
            studio.last_status = status;
        }
    }
    if let Some(folder) = &args.shots
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F12))
    {
        *shots += 1;
        let _ = std::fs::create_dir_all(folder);
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(folder.join(format!("{:03}.png", *shots))));
    }
    Ok(())
}
