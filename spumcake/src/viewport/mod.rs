//! The physically based view of a glTF set, on Bevy, as milestone 1 proved it: each set opened in a clip is
//! its own Bevy scene on its own render layer, seen by one camera that draws into part of an image that only
//! grows, in its camera's own aspect, only in the frames after its view changes. It draws only the part of
//! the camera's frame the canvas shows, so a view zoomed far in costs what the canvas does. The clip's canvas
//! shows the image.

pub mod gltf_scene;

use crate::egui;
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::light::{DirectionalLightShadowMap, EnvironmentMapLight, GlobalAmbientLight};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::render::view::{Msaa, Tonemapping};
use bevy_egui::{EguiTextureHandle, EguiUserTextures};
use gltf_scene::{ENVIRONMENT, ENVIRONMENT_STRENGTH, SUN_COLOR, SUN_DIRECTION, SUN_STRENGTH, Scene};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// Blender's units, as Bevy's default exposure expects: lux = W/m² × 683, nits = W/(m²·sr) × 683.
const LUMENS_PER_WATT: f32 = 683.0;
/// Bevy prepares new meshes, materials and shaders over the frames after they appear, so a changed view is
/// drawn for this many frames.
const SETTLE: u32 = 3;

/// One set as a clip shows it: what the clip asks for, and what the view gives back.
pub struct SetView {
    pub path: PathBuf,
    pub scene: Scene,
    /// The scene camera it is seen from.
    pub camera: usize,
    /// What the clip's canvas wants drawn.
    pub wanted: Part,
    /// The texture, where the drawn part ends in it, and the part it holds, once drawn.
    pub shown: Option<(egui::TextureId, [f32; 2], Part)>,
    /// How many times its camera has drawn.
    pub drawn: u64,
    /// The Orbit tool's turn of the camera, across and up, in radians; a new camera starts it again.
    pub orbit: [f32; 2],
    /// The middle of the set's bounds, which the Orbit turns about at its depth.
    center: Vec3,
}

impl SetView {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let scene = gltf_scene::load(&path)?;
        if scene.cameras.is_empty() {
            return Err(format!("{} has no camera to show it from.", path.display()));
        }
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for mesh in &scene.meshes {
            let world = mat4(&mesh.world);
            for p in &mesh.positions {
                let p = world.transform_point3(Vec3::from_array(*p));
                low = low.min(p);
                high = high.max(p);
            }
        }
        let center = if low.x <= high.x { (low + high) / 2.0 } else { Vec3::ZERO };
        Ok(Self { path, scene, camera: 0, wanted: Part::default(), shown: None, drawn: 0, orbit: [0.0, 0.0], center })
    }

    /// Where the camera is, turned by the Orbit about the point ahead of it at the depth of the set's middle.
    pub fn camera_transform(&self) -> Transform {
        let base = Transform::from_matrix(mat4(&self.scene.cameras[self.camera].world));
        if self.orbit == [0.0, 0.0] {
            return base;
        }
        let forward = *base.forward();
        let pivot = base.translation + forward * (self.center - base.translation).dot(forward).max(0.5);
        let turn = Quat::from_rotation_y(-self.orbit[0]) * Quat::from_axis_angle(*base.right(), -self.orbit[1]);
        Transform { translation: pivot + turn * (base.translation - pivot), rotation: turn * base.rotation, scale: base.scale }
    }

    /// The camera's frame: its aspect at 928 pixels high, as the scene's renders are made.
    pub fn frame_size(&self) -> [u32; 2] {
        let aspect = self.scene.cameras[self.camera].aspect;
        [(928.0 * aspect).round() as u32, 928]
    }
}

/// Part of the camera's frame, in physical pixels: the whole frame's size at the canvas's zoom, and where the
/// part in view starts in it and how big it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub full: UVec2,
    pub offset: UVec2,
    pub size: UVec2,
}

pub type Shared = Rc<RefCell<SetView>>;

/// Every set open in a clip, which the clips and the Bevy systems share on the main thread.
#[derive(Default)]
pub struct Sets {
    pub list: Vec<Shared>,
}

/// A set's Bevy side.
struct Spawned {
    set: Shared,
    camera: Entity,
    /// Everything spawned for the set, despawned when its clip closes.
    entities: Vec<Entity>,
    image: Handle<Image>,
    texture: egui::TextureId,
    camera_index: usize,
    orbit: [f32; 2],
    part: Part,
    capacity: UVec2,
    dirty: bool,
    settle: u32,
    /// When it last drew, so it draws at most once a refresh, though the frame draws twice.
    last_draw: Option<std::time::Instant>,
}

#[derive(Default)]
pub struct Views {
    spawned: Vec<Spawned>,
    /// Render layers are never reused while the app runs, so a new set never sees an old one's entities.
    next_layer: usize,
}

#[derive(Component)]
struct SetCamera;

pub struct ViewportPlugin;

impl Plugin for ViewportPlugin {
    fn build(&self, app: &mut App) {
        app.insert_non_send(Sets::default())
            .insert_non_send(Views::default())
            // Bevy's own size. Bevy frees a view's textures three frames after it last draws, and the view draws
            // only when it changes, so its first frame after sitting still rebuilds the shadow map: 27 to 47 ms
            // at 4096, 11 at 2048, with the diner's image the same to 0.02 of 255.
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            // No light but the scene's: Bevy otherwise adds an ambient light of its own, which Cycles has none of.
            .insert_resource(GlobalAmbientLight { brightness: 0.0, ..default() })
            // In Update, before Bevy sizes cameras and builds shadow cascades later in the frame.
            .add_systems(Update, sync);
    }
}

fn bevy_mesh(mesh: &gltf_scene::SceneMesh) -> Mesh {
    let mut out = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, mesh.positions.clone())
        .with_inserted_indices(Indices::U32(mesh.indices.clone()));
    if let Some(normals) = &mesh.normals {
        out.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals.clone());
    } else if mesh.smooth {
        out.compute_smooth_normals();
    } else {
        out.duplicate_vertices();
        out.compute_flat_normals();
    }
    out
}

/// An sRGB image to draw into, which also allows a plain view for renderers that expect encoded texels.
fn target_image(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x.max(1), size.y.max(1), TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.view_formats = &[TextureFormat::Rgba8Unorm];
    image
}

fn mat4(m: &[f32; 16]) -> Mat4 {
    Mat4::from_cols_array(m)
}

#[allow(clippy::too_many_arguments)]
fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    textures: &mut EguiUserTextures,
    set: &Shared,
    layer: usize,
    screen: UVec2,
) -> Spawned {
    let view = set.borrow();
    let layers = RenderLayers::layer(layer);
    let pbr: Vec<Handle<StandardMaterial>> = view
        .scene
        .materials
        .iter()
        .map(|m| {
            let [r, g, b] = m.base_color;
            let e = m.emission_strength * LUMENS_PER_WATT;
            materials.add(StandardMaterial {
                base_color: Color::linear_rgb(r, g, b),
                metallic: m.metallic,
                perceptual_roughness: m.roughness,
                emissive: LinearRgba::rgb(m.emission[0] * e, m.emission[1] * e, m.emission[2] * e),
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        })
        .collect();
    let mut entities = Vec::new();
    for mesh in &view.scene.meshes {
        entities.push(commands.spawn((Mesh3d(meshes.add(bevy_mesh(mesh))), MeshMaterial3d(pbr[mesh.material].clone()), Transform::from_matrix(mat4(&mesh.world)), layers.clone())).id());
    }
    let direction = Vec3::from_array(SUN_DIRECTION).normalize();
    let sun = commands.spawn((
        DirectionalLight {
            illuminance: SUN_STRENGTH * LUMENS_PER_WATT,
            color: Color::linear_rgb(SUN_COLOR[0], SUN_COLOR[1], SUN_COLOR[2]),
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::default().looking_to(direction, if direction.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y }),
        layers.clone(),
    )).id();
    entities.push(sun);
    // As large as the screen from the start: growing it while a dock is dragged reallocated it, and every
    // texture Bevy keeps for the view, mid-drag.
    let capacity = UVec2::new(screen.x.div_ceil(256) * 256, screen.y.div_ceil(256) * 256).max(UVec2::splat(256));
    let image = images.add(target_image(capacity));
    let texture = textures.add_image(EguiTextureHandle::Strong(image.clone()));
    let c = &view.scene.cameras[view.camera];
    let [r, g, b] = ENVIRONMENT;
    let mut environment = EnvironmentMapLight::solid_color(images, Color::linear_rgb(r, g, b));
    environment.intensity = ENVIRONMENT_STRENGTH * LUMENS_PER_WATT;
    let camera = commands
        .spawn((
            Camera3d::default(),
            Camera { clear_color: ClearColorConfig::Custom(Color::BLACK), is_active: false, ..default() },
            RenderTarget::Image(image.clone().into()),
            Projection::Perspective(PerspectiveProjection { fov: c.yfov, near: c.near, far: c.far, ..default() }),
            view.camera_transform(),
            environment,
            Msaa::Off,
            ScreenSpaceAmbientOcclusion::default(),
            Tonemapping::AgX,
            Bloom::NATURAL,
            layers,
            SetCamera,
        ))
        .id();
    entities.push(camera);
    Spawned { set: set.clone(), camera, entities, image, texture, camera_index: view.camera, orbit: view.orbit, part: Part::default(), capacity, dirty: true, settle: 0, last_draw: None }
}

#[allow(clippy::too_many_arguments)]
fn sync(
    mut commands: Commands,
    sets: NonSend<Sets>,
    mut views: NonSendMut<Views>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut textures: ResMut<EguiUserTextures>,
    mut cameras: Query<(&mut Camera, &mut Transform, &mut Projection), With<SetCamera>>,
    monitors: Query<&bevy::window::Monitor>,
    mut redraw: MessageWriter<bevy::window::RequestRedraw>,
) {
    let hz = monitors.iter().filter_map(|m| m.refresh_rate_millihertz).max().map(|mhz| mhz as f64 / 1000.0).unwrap_or(60.0);
    // A little under the refresh, so a draw due at the next refresh is not put off by a frame's jitter.
    let refresh = std::time::Duration::from_secs_f64(1.0 / hz.max(30.0) * 0.85);
    let screen = monitors.iter().map(|m| UVec2::new(m.physical_width, m.physical_height)).max_by_key(|s| s.x * s.y).unwrap_or(UVec2::new(1920, 1080));
    // Sets whose clips closed since the last frame leave, with everything spawned for them; new ones arrive.
    let gone: Vec<usize> = (0..views.spawned.len()).filter(|&n| !sets.list.iter().any(|s| Rc::ptr_eq(s, &views.spawned[n].set))).collect();
    for n in gone.into_iter().rev() {
        let spawned = views.spawned.remove(n);
        for entity in spawned.entities {
            commands.entity(entity).despawn();
        }
        textures.remove_image(spawned.image.id());
        images.remove(&spawned.image);
    }
    for set in &sets.list {
        if !views.spawned.iter().any(|s| Rc::ptr_eq(&s.set, set)) {
            views.next_layer += 1;
            let layer = views.next_layer;
            let spawned = spawn(&mut commands, &mut meshes, &mut materials, &mut images, &mut textures, set, layer, screen);
            views.spawned.push(spawned);
        }
    }
    for spawned in views.spawned.iter_mut() {
        let Ok((mut camera, mut transform, mut projection)) = cameras.get_mut(spawned.camera) else { continue };
        let mut view = spawned.set.borrow_mut();
        if view.camera != spawned.camera_index || view.orbit != spawned.orbit {
            let c = &view.scene.cameras[view.camera];
            *transform = view.camera_transform();
            *projection = Projection::Perspective(PerspectiveProjection { fov: c.yfov, near: c.near, far: c.far, ..default() });
            spawned.camera_index = view.camera;
            spawned.orbit = view.orbit;
            spawned.dirty = true;
        }
        // The canvas's artboard has the camera's aspect, so the whole frame is the artboard, and only the part
        // in view is drawn.
        let part = view.wanted;
        if part != spawned.part && part.size.x >= 16 && part.size.y >= 16 {
            let size = part.size;
            if size.x > spawned.capacity.x || size.y > spawned.capacity.y {
                let step = |v: u32| v.div_ceil(256) * 256;
                spawned.capacity = UVec2::new(step(size.x).max(spawned.capacity.x), step(size.y).max(spawned.capacity.y));
                if let Some(mut image) = images.get_mut(&spawned.image) {
                    image.resize(Extent3d { width: spawned.capacity.x, height: spawned.capacity.y, depth_or_array_layers: 1 });
                }
            }
            camera.viewport = Some(bevy::camera::Viewport { physical_position: UVec2::ZERO, physical_size: size, ..default() });
            camera.sub_camera_view = Some(bevy::camera::SubCameraView { full_size: part.full, offset: part.offset.as_vec2(), size });
            spawned.part = part;
            spawned.dirty = true;
        }
        if spawned.dirty && spawned.part.size.x >= 16 {
            spawned.settle = SETTLE;
            spawned.dirty = false;
        }
        // At most once a display refresh: the frame runs at twice the refresh while input lasts, and a 3D
        // draw between refreshes is never shown. A draw put off asks for the frame that makes it.
        let soon = spawned.last_draw.is_some_and(|at| at.elapsed() < refresh);
        camera.is_active = spawned.settle > 0 && !soon;
        if camera.is_active {
            spawned.settle -= 1;
            spawned.last_draw = Some(std::time::Instant::now());
            view.drawn += 1;
        } else if spawned.settle > 0 {
            redraw.write(bevy::window::RequestRedraw);
        }
        if spawned.part.size.x >= 16 {
            let size = spawned.part.size;
            let uv = [size.x as f32 / spawned.capacity.x as f32, size.y as f32 / spawned.capacity.y as f32];
            view.shown = Some((spawned.texture, uv, spawned.part));
        }
    }
}
