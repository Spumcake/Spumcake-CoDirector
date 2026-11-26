//! Renders a glTF scene in Cycles from one of its cameras, or every one, and writes the colour and the
//! object-index pass as PNGs, with a line per frame: the device, the samples and the time.
//!
//! cargo run --release --example render_gltf -- <scene.glb> <out folder> [--camera NAME|all]
//!     [--device optix|cuda|cpu] [--samples N] [--size WxH] [--materials]
//!
//! `--materials` renders the proof's material row instead of the file. The scene is read by the same code
//! the Bevy side of the proof uses, so both get the same triangles, cameras and object numbers.

#[path = "../../proofs/shared/gltf_scene.rs"]
mod gltf_scene;

use cycles::{Device, Material, Renderer, Settings};
use gltf_scene::{ENVIRONMENT, ENVIRONMENT_STRENGTH, SUN_ANGLE, SUN_COLOR, SUN_DIRECTION, SUN_STRENGTH, Scene};
use std::path::PathBuf;

struct Args {
    scene: PathBuf,
    out: PathBuf,
    camera: String,
    device: Device,
    samples: u32,
    size: Option<(u32, u32)>,
    materials: bool,
}

fn args() -> Args {
    let mut raw = std::env::args().skip(1);
    let scene = PathBuf::from(raw.next().expect("the scene file"));
    let out = PathBuf::from(raw.next().expect("the out folder"));
    let mut args = Args { scene, out, camera: "all".into(), device: Device::Optix, samples: 256, size: None, materials: false };
    while let Some(flag) = raw.next() {
        match flag.as_str() {
            "--camera" => args.camera = raw.next().unwrap(),
            "--device" => {
                args.device = match raw.next().unwrap().as_str() {
                    "cpu" => Device::Cpu,
                    "cuda" => Device::Cuda,
                    _ => Device::Optix,
                }
            }
            "--samples" => args.samples = raw.next().unwrap().parse().unwrap(),
            "--size" => {
                let text = raw.next().unwrap();
                let (w, h) = text.split_once('x').unwrap();
                args.size = Some((w.parse().unwrap(), h.parse().unwrap()));
            }
            "--materials" => args.materials = true,
            other => panic!("unknown flag {other}"),
        }
    }
    args
}

fn fill(renderer: &mut Renderer, scene: &Scene) {
    let materials: Vec<usize> = scene
        .materials
        .iter()
        .map(|m| {
            renderer.add_material(&Material {
                base_color: m.base_color,
                metallic: m.metallic,
                roughness: m.roughness,
                emission: m.emission,
                emission_strength: m.emission_strength,
            })
        })
        .collect();
    for mesh in &scene.meshes {
        renderer.add_mesh(&mesh.positions, &mesh.indices, mesh.smooth, materials[mesh.material], &mesh.world, mesh.object);
    }
    let environment = if std::env::var_os("SPUMCAKE_PROOF_NO_ENVIRONMENT").is_some() { 0.0 } else { ENVIRONMENT_STRENGTH };
    renderer.set_environment(ENVIRONMENT, environment);
    if std::env::var_os("SPUMCAKE_PROOF_NO_SUN").is_none() {
        renderer.add_sun(SUN_DIRECTION, SUN_COLOR, SUN_STRENGTH, SUN_ANGLE);
    }
}

fn srgb(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn main() {
    let args = args();
    std::fs::create_dir_all(&args.out).unwrap();
    let scene = if args.materials { gltf_scene::material_row() } else { gltf_scene::load(&args.scene).unwrap_or_else(|e| panic!("{e}")) };

    for camera in scene.cameras.iter().filter(|c| args.camera == "all" || c.name == args.camera) {
        let (width, height) = args.size.unwrap_or(((928.0 * camera.aspect).round() as u32, 928));
        let settings = Settings {
            device: args.device,
            width,
            height,
            samples: args.samples,
            denoise: true,
            install: Settings::built_install(),
        };
        let mut renderer = Renderer::new(&settings).unwrap_or_else(|e| panic!("{e}"));
        fill(&mut renderer, &scene);
        renderer.set_camera(&camera.world, camera.yfov, camera.near, camera.far);
        let frame = renderer.render().unwrap_or_else(|e| panic!("{}: {e}", camera.name));
        println!(
            "{}: {width} × {height} on {}, {} samples, denoised, {:.2} s",
            camera.name,
            renderer.device_name(),
            args.samples,
            frame.seconds
        );

        let colour = image::RgbaImage::from_fn(width, height, |x, y| {
            let i = ((y * width + x) * 4) as usize;
            image::Rgba([srgb(frame.rgba[i]), srgb(frame.rgba[i + 1]), srgb(frame.rgba[i + 2]), 255])
        });
        colour.save(args.out.join(format!("cycles-{}.png", camera.name))).unwrap();
        let ids = image::ImageBuffer::<image::Luma<u16>, Vec<u16>>::from_fn(width, height, |x, y| {
            image::Luma([frame.object_index[(y * width + x) as usize].round() as u16])
        });
        ids.save(args.out.join(format!("cycles-{}-ids.png", camera.name))).unwrap();
    }
}
