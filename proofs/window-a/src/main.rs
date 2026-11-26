//! The window-owner proof, arrangement A: Bevy owns the window through winit, egui draws the frame's
//! skeleton with bevy_egui, and the viewport is a Bevy camera rendering into an image egui shows.
//!
//! window-a <scene.glb | --materials> [--camera NAME] [--ids] [--docks L,R,B] [--windowed]
//!     [--capture PNG] [--log JSONL] [--exit-after SECONDS] [--continuous] [--status JSON] [--viewport WxH] [--window-shot PNG]
//!
//! It opens borderless and full screen, so screen coordinates are window coordinates for the input tool.
//! C cycles the scene's cameras; Escape quits. `--capture` saves the viewport as shown once it has settled.

#[path = "../../shared/bevy_scene.rs"]
mod bevy_scene;
#[path = "../../shared/gltf_scene.rs"]
mod gltf_scene;
#[path = "../../shared/pen.rs"]
mod pen;
#[path = "../../shared/skeleton.rs"]
mod skeleton;

use bevy::prelude::*;
use bevy_egui::egui;
use bevy::render::RenderPlugin;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, RawHandleWrapper, WindowMode};
use bevy::winit::{EventLoopProxyWrapper, UpdateMode, WinitSettings, WinitUserEvent};
use std::time::Duration;
use bevy_egui::{
    EguiContexts, EguiGlobalSettings, EguiPlugin, EguiPrimaryContextPass, EguiTextureHandle, EguiUserTextures,
    PrimaryEguiContext,
};
use bevy_scene::{Look, Viewport, ViewportCamera};
use std::path::PathBuf;

#[derive(Resource, Clone)]
struct Args {
    scene: Option<PathBuf>,
    camera: Option<String>,
    ids: bool,
    docks: [f32; 3],
    windowed: bool,
    capture: Option<PathBuf>,
    log: Option<PathBuf>,
    exit_after: Option<f64>,
    continuous: bool,
    /// A file rewritten whenever focus or the pointer changes, so the input tool presses only into this window.
    status: Option<PathBuf>,
    /// Render the view at this size, whatever the frame's middle measures.
    viewport: Option<[u32; 2]>,
    /// Save the whole window, frame and view, once the view has been captured.
    window_shot: Option<PathBuf>,
}

fn args() -> Args {
    let mut a = Args {
        scene: None,
        camera: None,
        ids: false,
        docks: [320.0, 280.0, 220.0],
        windowed: false,
        capture: None,
        log: None,
        exit_after: None,
        continuous: false,
        status: None,
        viewport: None,
        window_shot: None,
    };
    let mut raw = std::env::args().skip(1);
    while let Some(flag) = raw.next() {
        match flag.as_str() {
            "--materials" => a.scene = None,
            "--camera" => a.camera = raw.next(),
            "--ids" => a.ids = true,
            "--docks" => {
                let v: Vec<f32> = raw.next().unwrap().split(',').map(|x| x.parse().unwrap()).collect();
                a.docks = [v[0], v[1], v[2]];
            }
            "--windowed" => a.windowed = true,
            "--capture" => a.capture = raw.next().map(PathBuf::from),
            "--log" => a.log = raw.next().map(PathBuf::from),
            "--exit-after" => a.exit_after = raw.next().map(|s| s.parse().unwrap()),
            "--continuous" => a.continuous = true,
            "--status" => a.status = raw.next().map(PathBuf::from),
            "--window-shot" => a.window_shot = raw.next().map(PathBuf::from),
            "--viewport" => {
                let text = raw.next().unwrap();
                let (w, h) = text.split_once('x').unwrap();
                a.viewport = Some([w.parse().unwrap(), h.parse().unwrap()]);
            }
            other => a.scene = Some(PathBuf::from(other)),
        }
    }
    a
}

#[derive(Resource, Deref, DerefMut)]
struct Frame(skeleton::Skeleton);

/// When Bevy's render world finished each frame, in seconds since the skeleton started: the frames that
/// reach the screen, which Bevy renders on its own thread while the main world runs the next frame.
#[derive(Resource, Clone)]
struct Presented {
    epoch: std::time::Instant,
    times: std::sync::Arc<std::sync::Mutex<Vec<f64>>>,
}

fn record_presented(presented: Res<Presented>) {
    presented.times.lock().unwrap().push(presented.epoch.elapsed().as_secs_f64());
}

fn write_log(frame: &skeleton::Skeleton, presented: &Presented, path: &std::path::Path) {
    frame.write_log(path);
    let mut text = std::fs::read_to_string(path).unwrap();
    for t in presented.times.lock().unwrap().iter() {
        text.push_str(&format!("{{\"presented\":{t:.6}}}\n"));
    }
    std::fs::write(path, text).unwrap();
}

#[derive(Resource, Default)]
struct Timing {
    began: f64,
    drawn_this_frame: bool,
    stable_frames: u32,
    /// 0 waiting, 1 asked for a draw, 2 taken.
    capture: u8,
    resize_step: u32,
}

fn main() {
    let args = args();
    let skeleton = skeleton::Skeleton::with_docks(args.docks);
    let presented = Presented { epoch: skeleton.started(), times: Default::default() };
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(RenderPlugin { synchronous_pipeline_compilation: true, ..default() }).set(WindowPlugin {
        primary_window: Some(Window {
            title: "Spumcake proof: Bevy owns the window".into(),
            present_mode: PresentMode::AutoVsync,
            mode: if args.windowed { WindowMode::Windowed } else { WindowMode::BorderlessFullscreen(MonitorSelection::Primary) },
            resolution: (1600, 900).into(),
            ..default()
        }),
        ..default()
    }))
    .add_plugins(EguiPlugin::default())
    .insert_resource(if args.continuous {
        WinitSettings::game()
    } else {
        // Draw only on input, as a desktop app should; Bevy's desktop preset also wakes every 5 seconds.
        WinitSettings {
            focused_mode: UpdateMode::reactive(Duration::from_secs(3600)),
            unfocused_mode: UpdateMode::reactive_low_power(Duration::from_secs(3600)),
        }
    })
    .insert_resource(Frame(skeleton))
    .insert_resource(presented.clone())
    .insert_resource(Timing::default())
    .insert_resource(args)
    .add_systems(Startup, setup)
    .add_systems(First, begin_frame)
    // The viewport is resized and switched on in Update, from the size the last frame laid out, so Bevy's
    // camera sizing and shadow cascades, which run later in the frame, see it.
    .add_systems(Update, (connect_pen, keys, update_viewport).chain())
    .add_systems(EguiPrimaryContextPass, draw_frame)
    .add_systems(Last, end_frame);
    app.sub_app_mut(bevy::render::RenderApp)
        .insert_resource(presented)
        .add_systems(bevy::render::Render, record_presented.in_set(bevy::render::RenderSystems::Cleanup));
    app.run();
}

fn setup(
    mut commands: Commands,
    args: Res<Args>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut textures: ResMut<EguiUserTextures>,
    mut egui_settings: ResMut<EguiGlobalSettings>,
    wake: Res<EventLoopProxyWrapper>,
) {
    egui_settings.auto_create_primary_context = false;
    // A program told to exit after a time must exit then even with no input, when no frame would run:
    // wake the event loop once, just after that time, so the frame that exits runs.
    if let Some(after) = args.exit_after {
        let proxy = (**wake).clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(after + 0.1));
            let _ = proxy.send_event(WinitUserEvent::WakeUp);
        });
    }
    let scene = match &args.scene {
        Some(path) => gltf_scene::load(path).unwrap_or_else(|e| panic!("{e}")),
        None => gltf_scene::material_row(),
    };
    let camera = args
        .camera
        .as_ref()
        .and_then(|name| scene.cameras.iter().position(|c| &c.name == name))
        .unwrap_or(0);
    let size = UVec2::new(1, 1);
    let image = images.add(bevy_scene::target_image(size));
    textures.add_image(EguiTextureHandle::Strong(image.clone()));
    let viewport = Viewport {
        scene,
        camera,
        look: if args.ids { Look::Ids } else { Look::Pbr },
        image,
        size,
        capacity: size,
        dirty: true,
        settle: 0,
        drawn: 0,
    };
    bevy_scene::spawn(&mut commands, &mut meshes, &mut materials, &mut images, &viewport);
    commands.insert_resource(viewport);
    // The window's own camera, which only carries egui.
    commands.spawn((Camera2d, Camera { order: 1, ..default() }, PrimaryEguiContext));
}

fn begin_frame(frame: Res<Frame>, mut timing: ResMut<Timing>) {
    timing.began = frame.now();
}

fn connect_pen(world: &mut World) {
    if world.get_non_send::<pen::Pen>().is_some() {
        return;
    }
    let mut windows = world.query_filtered::<&RawHandleWrapper, With<PrimaryWindow>>();
    let Ok(handle) = windows.single(world) else { return };
    // Safety: the window lives as long as the app, and the pen is dropped with the app's resources.
    let pen = unsafe { pen::Pen::connect(handle.get_handle()) };
    if let Some(error) = &pen.error {
        warn!("pen not connected: {error}");
    }
    world.insert_non_send(pen);
}

fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    mut viewport: ResMut<Viewport>,
    mut camera: Query<(&mut Transform, &mut Projection), With<ViewportCamera>>,
    mut exit: MessageWriter<AppExit>,
    frame: Res<Frame>,
    args: Res<Args>,
    presented: Res<Presented>,
) {
    if keys.just_pressed(KeyCode::KeyC) {
        let next = (viewport.camera + 1) % viewport.scene.cameras.len();
        if let Ok((mut transform, mut projection)) = camera.single_mut() {
            bevy_scene::choose_camera(&mut viewport, next, &mut transform, &mut projection);
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        if let Some(log) = &args.log {
            write_log(&frame, &presented, log);
        }
        exit.write(AppExit::Success);
    }
}

fn draw_frame(mut contexts: EguiContexts, mut frame: ResMut<Frame>, viewport: Res<Viewport>, pen: Option<NonSendMut<pen::Pen>>) -> Result {
    if let Some(mut pen) = pen {
        for pressure in pen.read() {
            frame.pen_pressure(pressure);
        }
    }
    let drawn = [viewport.size.x, viewport.size.y];
    let texture = contexts.image_id(&viewport.image).map(|t| (t, viewport.uv_max(), drawn));
    let ctx = contexts.ctx_mut()?.clone();
    let mut root = egui::Ui::new(
        ctx.clone(),
        "frame".into(),
        egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect()),
    );
    let camera = &viewport.scene.cameras[viewport.camera].name;
    frame.status = format!(
        "A · Bevy owns the window · camera {camera} · viewport {} × {} · drawn {} times · {} frames",
        viewport.size.x,
        viewport.size.y,
        viewport.drawn,
        frame.frames.len()
    );
    skeleton::show(&mut root, &mut frame, texture);
    Ok(())
}

fn update_viewport(
    mut viewport: ResMut<Viewport>,
    mut images: ResMut<Assets<Image>>,
    mut camera: Query<&mut Camera, With<ViewportCamera>>,
    frame: Res<Frame>,
    mut timing: ResMut<Timing>,
    args: Res<Args>,
    mut commands: Commands,
) {
    let area = UVec2::new(frame.viewport_px[0], frame.viewport_px[1]);
    let [mut w, h] = args.viewport.unwrap_or_else(|| bevy_scene::fitted(area, viewport.aspect()).to_array());
    // For finding the resize cost: after 3 s, shrink the view by 2 px a frame for 100 frames.
    if std::env::var_os("SPUMCAKE_PROOF_RESIZE_TEST").is_some() && frame.now() > 3.0 {
        timing.resize_step += 1;
        if timing.resize_step <= 100 {
            w -= 2 * timing.resize_step;
        }
    }
    let before = viewport.drawn;
    if let Ok(mut camera) = camera.single_mut() {
        bevy_scene::update_camera(&mut viewport, &mut images, &mut camera, UVec2::new(w, h));
    }
    timing.drawn_this_frame = viewport.drawn != before;
    timing.stable_frames = if timing.drawn_this_frame { 0 } else { timing.stable_frames + 1 };
    // Capture after three seconds. Bevy's screenshot of an image records what a camera draws into it in that
    // frame, so the view is first marked for drawing, and the screenshot taken in a frame that draws it.
    if let Some(path) = &args.capture {
        match timing.capture {
            0 if frame.now() > 3.0 && viewport.drawn > 0 => {
                viewport.dirty = true;
                timing.capture = 1;
            }
            1 if timing.drawn_this_frame => {
                println!("viewport {} × {} in an area of {} × {}, drawn {} times", viewport.size.x, viewport.size.y, area.x, area.y, viewport.drawn);
                commands.spawn(Screenshot::image(viewport.image.clone())).observe(bevy_scene::crop_and_save(path.clone(), viewport.size));
                if let Some(shot) = &args.window_shot {
                    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(shot.clone()));
                }
                timing.capture = 2;
            }
            _ => {}
        }
    }
}

fn end_frame(
    mut frame: ResMut<Frame>,
    timing: Res<Timing>,
    args: Res<Args>,
    mut exit: MessageWriter<AppExit>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut last_status: Local<String>,
    presented: Res<Presented>,
) {
    frame.record(timing.began, timing.drawn_this_frame);
    if let (Some(path), Ok(window)) = (&args.status, window.single()) {
        let pointer = window.physical_cursor_position().map(|p| format!("[{:.0},{:.0}]", p.x, p.y)).unwrap_or("null".into());
        let status = format!(r#"{{"focused":{},"pointer":{pointer}}}"#, window.focused);
        if *last_status != status {
            std::fs::write(path, &status).ok();
            *last_status = status;
        }
    }
    if let Some(after) = args.exit_after
        && frame.now() > after
    {
        if let Some(log) = &args.log {
            write_log(&frame, &presented, log);
        }
        exit.write(AppExit::Success);
    }
}
