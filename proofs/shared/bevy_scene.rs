//! The proof's Bevy side: the scene from `gltf_scene`, lit like Cycles, seen by one camera that renders
//! into an image the frame shows. In its physically based look it has environment light, sun shadows,
//! ambient occlusion, bloom and filmic tonemapping; in its id look every object is drawn flat in a colour
//! that encodes its object number, with no tonemapping or anti-aliasing, for comparing with Cycles.
//!
//! Units follow Blender's, as Bevy's default exposure does: lux = W/m² × 683, nits = W/(m²·sr) × 683.

use super::gltf_scene::{self, ENVIRONMENT, ENVIRONMENT_STRENGTH, SUN_COLOR, SUN_DIRECTION, SUN_STRENGTH, Scene};
use bevy::asset::RenderAssetUsages;
use bevy::camera::RenderTarget;
use bevy::light::{DirectionalLightShadowMap, EnvironmentMapLight};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::{DebandDither, Msaa, Tonemapping};

const LUMENS_PER_WATT: f32 = 683.0;
const SETTLE: u32 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Pbr,
    Ids,
}

/// What the viewport shows and where.
#[derive(Resource)]
pub struct Viewport {
    pub scene: Scene,
    pub camera: usize,
    pub look: Look,
    pub image: Handle<Image>,
    /// The size the view is drawn at, in the top-left of the image.
    pub size: UVec2,
    /// The image's own size, which only grows, so resizing the view reallocates nothing on the GPU.
    pub capacity: UVec2,
    /// Set when the view must be drawn again. The camera then renders for `SETTLE` frames, since Bevy
    /// prepares new meshes and materials over the frames after they appear, and not otherwise.
    pub dirty: bool,
    pub settle: u32,
    /// How many frames the camera has rendered.
    pub drawn: u64,
}

#[derive(Component)]
pub struct ObjectId(pub u32);

#[derive(Component)]
pub struct ViewportCamera;

/// The id colour of an object number: its low byte in red and its high byte in green.
pub fn id_color(id: u32) -> Color {
    Color::srgb_u8((id & 0xFF) as u8, ((id >> 8) & 0xFF) as u8, 0)
}

fn mat4(m: &[f32; 16]) -> Mat4 {
    Mat4::from_cols_array(m)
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

/// An sRGB render target that also allows a plain view, so a renderer that expects gamma-encoded texels,
/// such as egui-wgpu, can sample the encoded bytes as they are.
pub fn target_image(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x.max(1), size.y.max(1), TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.view_formats = &[TextureFormat::Rgba8Unorm];
    image
}

/// Spawns the scene's meshes, lights and the viewport camera.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    viewport: &Viewport,
) {
    let scene = &viewport.scene;
    let pbr: Vec<Handle<StandardMaterial>> = scene
        .materials
        .iter()
        .map(|m| {
            let [r, g, b] = m.base_color;
            let e = m.emission_strength * LUMENS_PER_WATT;
            materials.add(StandardMaterial {
                base_color: Color::linear_rgb(r, g, b),
                metallic: m.metallic,
                perceptual_roughness: m.roughness,
                reflectance: 0.5,
                emissive: LinearRgba::rgb(m.emission[0] * e, m.emission[1] * e, m.emission[2] * e),
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        })
        .collect();
    for mesh in &scene.meshes {
        let material = match viewport.look {
            Look::Pbr => pbr[mesh.material].clone(),
            Look::Ids => materials.add(StandardMaterial {
                base_color: id_color(mesh.object),
                unlit: true,
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
        };
        commands.spawn((
            Mesh3d(meshes.add(bevy_mesh(mesh))),
            MeshMaterial3d(material),
            Transform::from_matrix(mat4(&mesh.world)),
            ObjectId(mesh.object),
        ));
    }

    // For checks: SPUMCAKE_PROOF_NO_SUN and SPUMCAKE_PROOF_NO_ENVIRONMENT leave out the sun or the environment.
    let sun = if std::env::var_os("SPUMCAKE_PROOF_NO_SUN").is_some() { 0.0 } else { SUN_STRENGTH };
    let environment_strength = if std::env::var_os("SPUMCAKE_PROOF_NO_ENVIRONMENT").is_some() { 0.0 } else { ENVIRONMENT_STRENGTH };
    let direction = Vec3::from_array(SUN_DIRECTION).normalize();
    commands.spawn((
        DirectionalLight {
            illuminance: sun * LUMENS_PER_WATT,
            color: Color::linear_rgb(SUN_COLOR[0], SUN_COLOR[1], SUN_COLOR[2]),
            shadow_maps_enabled: viewport.look == Look::Pbr,
            ..default()
        },
        Transform::default().looking_to(direction, if direction.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y }),
    ));
    commands.insert_resource(DirectionalLightShadowMap { size: 4096 });
    // No light but the scene's: Bevy otherwise adds an ambient light of its own, which Cycles has no match for.
    commands.insert_resource(bevy::light::GlobalAmbientLight { brightness: 0.0, ..default() });

    let camera = &scene.cameras[viewport.camera];
    let mut entity = commands.spawn((
        Camera3d::default(),
        Camera { clear_color: ClearColorConfig::Custom(Color::BLACK), is_active: false, ..default() },
        RenderTarget::Image(viewport.image.clone().into()),
        Projection::Perspective(PerspectiveProjection {
            fov: camera.yfov,
            near: camera.near,
            far: camera.far,
            ..default()
        }),
        Transform::from_matrix(mat4(&camera.world)),
        ViewportCamera,
    ));
    match viewport.look {
        Look::Pbr => {
            let [r, g, b] = ENVIRONMENT;
            let mut environment = EnvironmentMapLight::solid_color(images, Color::linear_rgb(r, g, b));
            environment.intensity = environment_strength * LUMENS_PER_WATT;
            entity.insert((environment, Msaa::Off, ScreenSpaceAmbientOcclusion::default()));
            // Plain, as Cycles' standard view writes, when comparing with it: sRGB without tonemapping or bloom.
            if std::env::var_os("SPUMCAKE_PROOF_PLAIN").is_some() {
                entity.insert(Tonemapping::None);
            } else {
                entity.insert((Tonemapping::AgX, Bloom::NATURAL));
            }
        }
        Look::Ids => {
            entity.insert((Msaa::Off, Tonemapping::None, DebandDither::Disabled));
        }
    }
}

/// Points the viewport camera at the scene camera `index`, and marks the view to be drawn again.
pub fn choose_camera(viewport: &mut Viewport, index: usize, camera: &mut Transform, projection: &mut Projection) {
    viewport.camera = index;
    let c = &viewport.scene.cameras[index];
    *camera = Transform::from_matrix(mat4(&c.world));
    *projection = Projection::Perspective(PerspectiveProjection { fov: c.yfov, near: c.near, far: c.far, ..default() });
    viewport.dirty = true;
}

/// The largest size of the camera's `aspect` that fits in `area`: the camera's own framing, with bars
/// beside or above it, as Blender's camera view shows it.
pub fn fitted(area: UVec2, aspect: f32) -> UVec2 {
    if area.x == 0 || area.y == 0 {
        return UVec2::ZERO;
    }
    if area.x as f32 / area.y as f32 > aspect {
        UVec2::new(((area.y as f32 * aspect).round() as u32).max(1), area.y)
    } else {
        UVec2::new(area.x, ((area.x as f32 / aspect).round() as u32).max(1))
    }
}

impl Viewport {
    /// The shown camera's aspect, width over height.
    pub fn aspect(&self) -> f32 {
        self.scene.cameras[self.camera].aspect
    }

    /// Where the drawn view ends in the image, as texture coordinates.
    pub fn uv_max(&self) -> [f32; 2] {
        [self.size.x as f32 / self.capacity.x.max(1) as f32, self.size.y as f32 / self.capacity.y.max(1) as f32]
    }
}

/// Each frame: renders the viewport camera only when the view is dirty. When the frame's middle has changed
/// size, the camera draws into that much of the image, which grows, in steps of 256, only when too small.
pub fn update_camera(viewport: &mut Viewport, images: &mut Assets<Image>, camera: &mut Camera, size: UVec2) {
    if size != viewport.size && size.x > 0 && size.y > 0 {
        if size.x > viewport.capacity.x || size.y > viewport.capacity.y {
            let step = |v: u32| v.div_ceil(256) * 256;
            viewport.capacity = UVec2::new(step(size.x).max(viewport.capacity.x), step(size.y).max(viewport.capacity.y));
            if let Some(mut image) = images.get_mut(&viewport.image) {
                image.resize(bevy::render::render_resource::Extent3d {
                    width: viewport.capacity.x,
                    height: viewport.capacity.y,
                    depth_or_array_layers: 1,
                });
            }
        }
        camera.viewport = Some(bevy::camera::Viewport { physical_position: UVec2::ZERO, physical_size: size, ..default() });
        viewport.size = size;
        viewport.dirty = true;
    }
    // Nothing is drawn until the view has a real size: a 1 × 1 image is too small for ambient occlusion.
    let ready = viewport.size.x >= 16 && viewport.size.y >= 16;
    if viewport.dirty && ready {
        viewport.settle = std::env::var("SPUMCAKE_PROOF_SETTLE").ok().and_then(|s| s.parse().ok()).unwrap_or(SETTLE);
        viewport.dirty = false;
    }
    camera.is_active = viewport.settle > 0;
    if camera.is_active {
        viewport.settle -= 1;
        viewport.drawn += 1;
    }
}

/// Saves a screenshot of the viewport's image cropped to the drawn view.
pub fn crop_and_save(path: std::path::PathBuf, size: UVec2) -> impl FnMut(On<bevy::render::view::screenshot::ScreenshotCaptured>) {
    move |captured| {
        let image = captured.image.clone().try_into_dynamic().expect("a screenshot converts to an image");
        image.crop_imm(0, 0, size.x, size.y).to_rgb8().save(&path).expect("could not save the screenshot");
    }
}
