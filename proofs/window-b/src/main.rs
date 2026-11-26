//! The window-owner proof, arrangement B: egui owns the window through eframe on wgpu, and Bevy's renderer
//! runs headless on eframe's own device, updated by hand only when the view must be drawn, into an image
//! egui shows.
//!
//! window-b <scene.glb | --materials> [--camera NAME] [--ids] [--docks L,R,B] [--windowed]
//!     [--capture PNG] [--log JSONL] [--exit-after SECONDS] [--continuous] [--status JSON] [--viewport WxH] [--window-shot PNG]
//!
//! It opens full screen, so screen coordinates are window coordinates for the input tool.
//! C cycles the scene's cameras; Escape quits. `--capture` saves the viewport as shown once it has settled.

#[path = "../../shared/bevy_scene.rs"]
mod bevy_scene;
#[path = "../../shared/gltf_scene.rs"]
mod gltf_scene;
#[path = "../../shared/pen.rs"]
mod pen;
#[path = "../../shared/skeleton.rs"]
mod skeleton;

use bevy::app::PluginsState;
use bevy::prelude::{
    Assets, Camera, DefaultPlugins, Image, Mesh, PluginGroup, Projection, Query, ResMut, StandardMaterial, Transform,
    UVec2, With, default,
};
use bevy::render::render_asset::RenderAssets;
use bevy::render::renderer::{RenderAdapter, RenderAdapterInfo, RenderDevice, RenderInstance, RenderQueue};
use bevy::render::settings::RenderCreation;
use bevy::render::texture::GpuImage;
use bevy::render::view::screenshot::Screenshot;
use bevy::render::{RenderApp, RenderPlugin};
use bevy::window::{ExitCondition, WindowPlugin};
use bevy_scene::{Look, Viewport, ViewportCamera};
use eframe::egui;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupExisting};
use eframe::wgpu;
use std::path::PathBuf;

#[derive(Clone)]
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

/// The device both eframe and Bevy render with, made the way Bevy makes its own.
fn device() -> (wgpu::Instance, wgpu::Adapter, wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .expect("no GPU adapter");
    let mut features = adapter.features();
    if adapter.get_info().device_type == wgpu::DeviceType::DiscreteGpu {
        features.remove(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS);
    }
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("shared"),
        required_features: features,
        required_limits: adapter.limits(),
        // As Bevy asks for its own device.
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        memory_hints: wgpu::MemoryHints::default(),
        trace: wgpu::Trace::Off,
    }))
    .expect("no GPU device");
    (instance, adapter, device, queue)
}

/// The size the viewport should be drawn at; read by the Bevy system that resizes and activates the camera.
#[derive(bevy::prelude::Resource, Default)]
struct Wanted(UVec2);

fn update_viewport(
    wanted: bevy::prelude::Res<Wanted>,
    mut viewport: ResMut<Viewport>,
    mut images: ResMut<Assets<Image>>,
    mut camera: Query<&mut Camera, With<ViewportCamera>>,
) {
    if let Ok(mut camera) = camera.single_mut() {
        bevy_scene::update_camera(&mut viewport, &mut images, &mut camera, wanted.0);
    }
}

struct Proof {
    args: Args,
    bevy: bevy::app::App,
    skeleton: skeleton::Skeleton,
    pen: pen::Pen,
    texture: Option<egui::TextureId>,
    /// The texture egui was given a view of, so a new one (after a resize) is registered again.
    shown_texture: Option<wgpu::Texture>,
    stable_frames: u32,
    capture_frames: Option<u32>,
    last_status: String,
    resize_step: u32,
}

impl Proof {
    /// Draws the view with Bevy when it must be, and hands egui the image's texture. Returns whether it drew.
    fn render(&mut self, frame: &eframe::Frame) -> bool {
        let area = UVec2::new(self.skeleton.viewport_px[0], self.skeleton.viewport_px[1]);
        let aspect = self.bevy.world().resource::<Viewport>().aspect();
        let mut wanted = self.args.viewport.map(UVec2::from_array).unwrap_or_else(|| bevy_scene::fitted(area, aspect));
        // For finding the resize cost: after 3 s, shrink the view by 2 px a frame for 100 frames.
        if std::env::var_os("SPUMCAKE_PROOF_RESIZE_TEST").is_some() && self.skeleton.now() > 3.0 {
            self.resize_step += 1;
            if self.resize_step <= 100 {
                wanted = UVec2::new(wanted.x - 2 * self.resize_step, wanted.y);
            }
        }
        let world = self.bevy.world_mut();
        world.resource_mut::<Wanted>().0 = wanted;
        let viewport = world.resource::<Viewport>();
        let must_draw = viewport.dirty || (wanted != viewport.size && wanted.x > 0 && wanted.y > 0);
        let capturing = self.capture_frames.is_some();
        if !must_draw && !capturing {
            return false;
        }
        let before = viewport.drawn;
        self.bevy.update();
        let drawn = self.bevy.world().resource::<Viewport>().drawn != before;

        // Show the image Bevy rendered into.
        let handle = self.bevy.world().resource::<Viewport>().image.clone();
        let render_world = self.bevy.sub_app(RenderApp).world();
        if let Some(gpu) = render_world.resource::<RenderAssets<GpuImage>>().get(&handle) {
            let texture: &wgpu::Texture = &gpu.texture;
            if self.shown_texture.as_ref() != Some(texture) {
                // egui-wgpu expects gamma-encoded texels, so it gets a plain view of the sRGB image.
                let view = texture.create_view(&wgpu::TextureViewDescriptor {
                    format: Some(wgpu::TextureFormat::Rgba8Unorm),
                    ..Default::default()
                });
                let state = frame.wgpu_render_state().expect("eframe runs on wgpu");
                let mut renderer = state.renderer.write();
                match self.texture {
                    Some(id) => renderer.update_egui_texture_from_wgpu_texture(&state.device, &view, wgpu::FilterMode::Nearest, id),
                    None => self.texture = Some(renderer.register_native_texture(&state.device, &view, wgpu::FilterMode::Nearest)),
                }
                self.shown_texture = Some(texture.clone());
            }
        }
        drawn
    }
}

impl eframe::App for Proof {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let began = self.skeleton.now();
        for pressure in self.pen.read() {
            self.skeleton.pen_pressure(pressure);
        }
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.key_pressed(egui::Key::C)) {
            self.bevy.world_mut().resource_scope(|world, mut viewport: bevy::prelude::Mut<Viewport>| {
                let next = (viewport.camera + 1) % viewport.scene.cameras.len();
                let mut query = world.query_filtered::<(&mut Transform, &mut Projection), With<ViewportCamera>>();
                if let Ok((mut transform, mut projection)) = query.single_mut(world) {
                    bevy_scene::choose_camera(&mut viewport, next, &mut transform, &mut projection);
                }
            });
        }

        // Capture after three seconds. Bevy's screenshot of an image records what a camera draws into it in
        // that frame, so the view is marked for drawing and the screenshot taken in the update that draws it;
        // a few more updates bring its readback home.
        if let Some(path) = &self.args.capture {
            match self.capture_frames {
                None if self.skeleton.now() > 3.0 && self.bevy.world().resource::<Viewport>().drawn > 0 => {
                    let world = self.bevy.world_mut();
                    let (image, size) = {
                        let mut viewport = world.resource_mut::<Viewport>();
                        viewport.dirty = true;
                        (viewport.image.clone(), viewport.size)
                    };
                    world.spawn(Screenshot::image(image)).observe(bevy_scene::crop_and_save(path.clone(), size));
                    if let Some(shot) = self.args.window_shot.clone() {
                        ctx.request_screenshot(move |image| {
                            let [w, h] = image.size;
                            let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                            image::RgbaImage::from_raw(w as u32, h as u32, bytes).unwrap().save(&shot).unwrap();
                        });
                    }
                    self.capture_frames = Some(0);
                }
                Some(n) if n < 10 => self.capture_frames = Some(n + 1),
                _ => {}
            }
        }
        let drawn = self.render(frame);
        if self.capture_frames == Some(0) {
            let viewport = self.bevy.world().resource::<Viewport>();
            let area = self.skeleton.viewport_px;
            println!("viewport {} × {} in an area of {} × {}, drawn {} times", viewport.size.x, viewport.size.y, area[0], area[1], viewport.drawn);
        }
        let viewport = self.bevy.world().resource::<Viewport>();
        let camera = viewport.scene.cameras[viewport.camera].name.clone();
        self.skeleton.status = format!(
            "B · egui owns the window · camera {camera} · viewport {} × {} · drawn {} times · {} frames",
            viewport.size.x,
            viewport.size.y,
            viewport.drawn,
            self.skeleton.frames.len()
        );
        let (uv, shown_size, aspect) = {
            let viewport = self.bevy.world().resource::<Viewport>();
            (viewport.uv_max(), viewport.size, viewport.aspect())
        };
        let laid_out = skeleton::show(ui, &mut self.skeleton, self.texture.map(|t| (t, uv, shown_size.to_array())));
        let wanted = self.args.viewport.map(UVec2::from_array).unwrap_or_else(|| bevy_scene::fitted(UVec2::from_array(laid_out), aspect));
        if wanted != shown_size {
            ctx.request_repaint();
        }
        self.skeleton.record(began, drawn);
        if let Some(path) = &self.args.status {
            let (focused, pointer, ppp) = ctx.input(|i| (i.focused, i.pointer.latest_pos(), i.pixels_per_point));
            let pointer = pointer.map(|p| format!("[{:.0},{:.0}]", p.x * ppp, p.y * ppp)).unwrap_or("null".into());
            let status = format!(r#"{{"focused":{focused},"pointer":{pointer}}}"#);
            if self.last_status != status {
                std::fs::write(path, &status).ok();
                self.last_status = status;
            }
        }

        self.stable_frames = if drawn { 0 } else { self.stable_frames + 1 };
        if self.args.continuous || self.capture_frames.is_some() {
            ctx.request_repaint();
        }
        let done = self.args.exit_after.is_some_and(|after| self.skeleton.now() > after);
        // Exit on time even with no input: one repaint is asked for just after the exit time.
        if let Some(after) = self.args.exit_after
            && !done
        {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(after - self.skeleton.now() + 0.1));
        }
        if done || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if let Some(log) = &self.args.log {
                self.skeleton.write_log(log);
                // eframe paints each frame as ui() returns, waiting for the display: a frame's start is when the
                // one before reached the screen.
                let mut text = std::fs::read_to_string(log).unwrap();
                for f in &self.skeleton.frames {
                    text.push_str(&format!("{{\"presented\":{:.6}}}\n", f.at));
                }
                std::fs::write(log, text).unwrap();
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn main() -> eframe::Result {
    let args = args();
    let (instance, adapter, device, queue) = device();

    // Bevy, headless, on the same device.
    let mut bevy = bevy::app::App::new();
    bevy.add_plugins(
        DefaultPlugins
            .set(RenderPlugin {
                render_creation: RenderCreation::manual(
                    RenderDevice::new(device.clone()),
                    RenderQueue::new(queue.clone()),
                    RenderAdapterInfo::new(adapter.get_info()),
                    RenderAdapter::new(adapter.clone()),
                    RenderInstance::new(instance.clone()),
                ),
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, close_when_requested: false, ..default() })
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>(),
    );
    while bevy.plugins_state() == PluginsState::Adding {
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    bevy.finish();
    bevy.cleanup();

    let scene = match &args.scene {
        Some(path) => gltf_scene::load(path).unwrap_or_else(|e| panic!("{e}")),
        None => gltf_scene::material_row(),
    };
    let camera = args.camera.as_ref().and_then(|name| scene.cameras.iter().position(|c| &c.name == name)).unwrap_or(0);
    {
        let world = bevy.world_mut();
        let size = UVec2::new(1, 1);
        let image = world.resource_mut::<Assets<Image>>().add(bevy_scene::target_image(size));
        let viewport = Viewport { scene, camera, look: if args.ids { Look::Ids } else { Look::Pbr }, image, size, capacity: size, dirty: true, settle: 0, drawn: 0 };
        world.resource_scope(|world, mut meshes: bevy::prelude::Mut<Assets<Mesh>>| {
            world.resource_scope(|world, mut materials: bevy::prelude::Mut<Assets<StandardMaterial>>| {
                world.resource_scope(|world, mut images: bevy::prelude::Mut<Assets<Image>>| {
                    let mut commands = world.commands();
                    bevy_scene::spawn(&mut commands, &mut meshes, &mut materials, &mut images, &viewport);
                });
            });
        });
        world.flush();
        world.insert_resource(viewport);
        world.insert_resource(Wanted::default());
    }
    bevy.add_systems(bevy::prelude::Update, update_viewport);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Spumcake proof: egui owns the window")
            .with_fullscreen(!args.windowed)
            .with_inner_size([1600.0, 900.0]),
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: WgpuConfiguration {
            wgpu_setup: WgpuSetup::Existing(WgpuSetupExisting { instance, adapter, device, queue }),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "spumcake-proof-b",
        options,
        Box::new(move |cc| {
            // Safety: the pen is dropped with the app, before the window and display close.
            let pen = unsafe { pen::Pen::connect(cc) };
            if let Some(error) = &pen.error {
                eprintln!("pen not connected: {error}");
            }
            let docks = args.docks;
            Ok(Box::new(Proof {
                args,
                bevy,
                skeleton: skeleton::Skeleton::with_docks(docks),
                pen,
                texture: None,
                shown_texture: None,
                stable_frames: 0,
                capture_frames: None,
                last_status: String::new(),
                resize_step: 0,
            }))
        }),
    )
}
