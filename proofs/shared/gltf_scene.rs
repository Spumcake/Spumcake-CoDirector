//! One reading of a glTF scene for both renderers in the proof, so Cycles and Bevy get the same triangles,
//! transforms, materials, cameras and object numbers. Also the material row and the lighting they share.

use std::path::Path;

/// The lighting both renderers share. The sun's direction is where its light travels, in glTF's y-up world.
pub const ENVIRONMENT: [f32; 3] = [0.55, 0.62, 0.75];
pub const ENVIRONMENT_STRENGTH: f32 = 0.6;
pub const SUN_DIRECTION: [f32; 3] = [-0.45, -0.75, -0.48];
pub const SUN_COLOR: [f32; 3] = [1.0, 0.95, 0.88];
pub const SUN_STRENGTH: f32 = 3.0;
pub const SUN_ANGLE: f32 = 0.0093;

#[derive(Clone, Debug)]
pub struct SceneMaterial {
    pub name: String,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emission: [f32; 3],
    pub emission_strength: f32,
}

#[derive(Clone, Debug)]
pub struct SceneMesh {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub smooth: bool,
    pub material: usize,
    /// The file's own normals, when it has them.
    pub normals: Option<Vec<[f32; 3]>>,
    /// Column-major.
    pub world: [f32; 16],
    /// The glTF node's index plus one, so 0 is nothing.
    pub object: u32,
}

#[derive(Clone, Debug)]
pub struct SceneCamera {
    pub name: String,
    /// Column-major; the camera looks down its -Z with +Y up.
    pub world: [f32; 16],
    pub yfov: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub materials: Vec<SceneMaterial>,
    pub meshes: Vec<SceneMesh>,
    /// Sorted by name.
    pub cameras: Vec<SceneCamera>,
}

pub const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

pub fn multiply(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for column in 0..4 {
        for row in 0..4 {
            out[column * 4 + row] = (0..4).map(|k| a[k * 4 + row] * b[column * 4 + k]).sum();
        }
    }
    out
}

fn flat(m: [[f32; 4]; 4]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for (c, column) in m.iter().enumerate() {
        out[c * 4..c * 4 + 4].copy_from_slice(column);
    }
    out
}

pub fn load(path: &Path) -> Result<Scene, String> {
    let (document, buffers, _) = gltf::import(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut scene = Scene::default();
    for m in document.materials() {
        let pbr = m.pbr_metallic_roughness();
        let [r, g, b, _] = pbr.base_color_factor();
        // Emission is the file's own: its emissive factor, times its emissive strength when it has one.
        scene.materials.push(SceneMaterial {
            name: m.name().unwrap_or("").to_string(),
            base_color: [r, g, b],
            metallic: pbr.metallic_factor(),
            roughness: pbr.roughness_factor(),
            emission: m.emissive_factor(),
            emission_strength: m.emissive_strength().unwrap_or(1.0),
        });
    }
    let fallback = scene.materials.len();
    scene.materials.push(SceneMaterial {
        name: "fallback".into(),
        base_color: [0.8; 3],
        metallic: 0.0,
        roughness: 0.5,
        emission: [0.0; 3],
        emission_strength: 0.0,
    });

    let root = document.default_scene().or_else(|| document.scenes().next()).ok_or("the file has no scene")?;
    let mut stack: Vec<(gltf::Node, [f32; 16])> = root.nodes().map(|n| (n, IDENTITY)).collect();
    while let Some((node, parent)) = stack.pop() {
        let world = multiply(&parent, &flat(node.transform().matrix()));
        if let Some(mesh) = node.mesh() {
            for primitive in mesh.primitives() {
                let reader = primitive.reader(|b| Some(&buffers[b.index()]));
                let positions: Vec<[f32; 3]> = reader.read_positions().ok_or("a mesh without positions")?.collect();
                let indices: Vec<u32> = match reader.read_indices() {
                    Some(i) => i.into_u32().collect(),
                    None => (0..positions.len() as u32).collect(),
                };
                let normals = reader.read_normals().map(|n| n.collect());
                scene.meshes.push(SceneMesh {
                    positions,
                    indices,
                    smooth: false,
                    material: primitive.material().index().unwrap_or(fallback),
                    normals,
                    world,
                    object: node.index() as u32 + 1,
                });
            }
        }
        if let Some(camera) = node.camera()
            && let gltf::camera::Projection::Perspective(p) = camera.projection()
        {
            scene.cameras.push(SceneCamera {
                name: node.name().unwrap_or("camera").to_string(),
                world,
                yfov: p.yfov(),
                aspect: p.aspect_ratio().unwrap_or(16.0 / 9.0),
                near: p.znear(),
                far: p.zfar().unwrap_or(1000.0),
            });
        }
        for child in node.children() {
            stack.push((child, world));
        }
    }
    scene.cameras.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(scene)
}

/// A UV sphere.
fn sphere(radius: f32, rings: u32, segments: u32) -> (Vec<[f32; 3]>, Vec<u32>) {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for ring in 0..=rings {
        let v = std::f32::consts::PI * ring as f32 / rings as f32;
        for segment in 0..=segments {
            let u = std::f32::consts::TAU * segment as f32 / segments as f32;
            positions.push([radius * v.sin() * u.cos(), radius * v.cos(), radius * v.sin() * u.sin()]);
        }
    }
    for ring in 0..rings {
        for segment in 0..segments {
            let a = ring * (segments + 1) + segment;
            let b = a + segments + 1;
            indices.extend_from_slice(&[a, a + 1, b, b, a + 1, b + 1]);
        }
    }
    (positions, indices)
}

/// A camera at `eye` looking at `target`, +Y up.
pub fn look_at(eye: [f32; 3], target: [f32; 3]) -> [f32; 16] {
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let norm = |a: [f32; 3]| {
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        [a[0] / l, a[1] / l, a[2] / l]
    };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let back = norm(sub(eye, target));
    let right = norm(cross([0.0, 1.0, 0.0], back));
    let up = cross(back, right);
    [right[0], right[1], right[2], 0.0, up[0], up[1], up[2], 0.0, back[0], back[1], back[2], 0.0, eye[0], eye[1], eye[2], 1.0]
}

/// Spheres of metallic 0 and 1 and roughness 0 to 1 in quarters, on a grey floor, with a camera framing them.
pub fn material_row() -> Scene {
    let mut scene = Scene::default();
    let (positions, indices) = sphere(0.4, 48, 96);
    let mut object = 1;
    for (row, metallic) in [0.0f32, 1.0].into_iter().enumerate() {
        for column in 0..5 {
            let roughness = column as f32 / 4.0;
            scene.materials.push(SceneMaterial {
                name: format!("metallic {metallic} roughness {roughness}"),
                base_color: [0.8, 0.25, 0.15],
                metallic,
                roughness,
                emission: [0.0; 3],
                emission_strength: 0.0,
            });
            let mut world = IDENTITY;
            world[12] = column as f32 - 2.0;
            world[13] = 0.4;
            world[14] = row as f32 - 0.5;
            scene.meshes.push(SceneMesh {
                positions: positions.clone(),
                indices: indices.clone(),
                smooth: true,
                material: scene.materials.len() - 1,
                normals: None,
                world,
                object,
            });
            object += 1;
        }
    }
    scene.materials.push(SceneMaterial {
        name: "floor".into(),
        base_color: [0.5; 3],
        metallic: 0.0,
        roughness: 0.8,
        emission: [0.0; 3],
        emission_strength: 0.0,
    });
    let s = 6.0;
    scene.meshes.push(SceneMesh {
        positions: vec![[-s, 0.0, -s], [s, 0.0, -s], [s, 0.0, s], [-s, 0.0, s]],
        indices: vec![0, 2, 1, 0, 3, 2],
        smooth: false,
        material: scene.materials.len() - 1,
        normals: None,
        world: IDENTITY,
        object,
    });
    scene.cameras.push(SceneCamera {
        name: "materials".into(),
        world: look_at([0.0, 2.6, 4.6], [0.0, 0.3, 0.0]),
        yfov: 0.6,
        aspect: 16.0 / 9.0,
        near: 0.1,
        far: 100.0,
    });
    scene
}
