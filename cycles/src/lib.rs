//! Cycles, Blender's path tracer, embedded as a library. A scene is triangles in world space with
//! metallic-roughness materials, a glTF-style camera, a uniform environment and suns; a render fills the
//! colour, depth, normal and object-index passes.

use std::ffi::{CString, c_char, c_int};
use std::path::{Path, PathBuf};

mod ffi {
    use std::ffi::{c_char, c_int, c_uint};

    #[repr(C)]
    pub struct SpcRenderer {
        _private: [u8; 0],
    }

    #[repr(C)]
    pub struct SpcSettings {
        pub device: c_int,
        pub width: c_int,
        pub height: c_int,
        pub samples: c_int,
        pub denoise: c_int,
        pub install: *const c_char,
    }

    unsafe extern "C" {
        pub fn spc_new(settings: *const SpcSettings, error: *mut c_char, error_len: c_int) -> *mut SpcRenderer;
        pub fn spc_free(renderer: *mut SpcRenderer);
        pub fn spc_device_name(renderer: *const SpcRenderer, out: *mut c_char, out_len: c_int);
        pub fn spc_add_material(
            renderer: *mut SpcRenderer,
            base_color: *const f32,
            metallic: f32,
            roughness: f32,
            emission: *const f32,
            emission_strength: f32,
        ) -> c_int;
        pub fn spc_add_mesh(
            renderer: *mut SpcRenderer,
            positions: *const f32,
            vertex_count: c_int,
            indices: *const c_uint,
            triangle_count: c_int,
            smooth: c_int,
            material: c_int,
            world: *const f32,
            object_index: c_int,
        );
        pub fn spc_set_camera(renderer: *mut SpcRenderer, world: *const f32, yfov: f32, near: f32, far: f32);
        pub fn spc_set_environment(renderer: *mut SpcRenderer, color: *const f32, strength: f32);
        pub fn spc_add_sun(renderer: *mut SpcRenderer, direction: *const f32, color: *const f32, strength: f32, angle: f32);
        pub fn spc_render(
            renderer: *mut SpcRenderer,
            rgba: *mut f32,
            depth: *mut f32,
            normal: *mut f32,
            object_index: *mut f32,
            seconds: *mut f64,
            error: *mut c_char,
            error_len: c_int,
        ) -> c_int;
    }
}

/// Which device renders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Device {
    Cpu,
    Cuda,
    Optix,
}

/// How a renderer is made.
#[derive(Clone, Debug)]
pub struct Settings {
    pub device: Device,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub denoise: bool,
    /// Cycles' install folder, which holds the compiled GPU kernels.
    pub install: PathBuf,
}

impl Settings {
    /// The install folder this crate was built against.
    pub fn built_install() -> PathBuf {
        PathBuf::from(env!("SPUMCAKE_CYCLES_INSTALL"))
    }
}

/// A metallic-roughness material, as glTF defines it. Colours are linear.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub emission: [f32; 3],
    pub emission_strength: f32,
}

/// A finished frame, top row first.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Linear colour, four floats a pixel.
    pub rgba: Vec<f32>,
    /// Distance from the camera, one float a pixel.
    pub depth: Vec<f32>,
    /// World-space normals, three floats a pixel.
    pub normal: Vec<f32>,
    /// Each pixel's object index, as given to `add_mesh`; 0 where nothing was hit.
    pub object_index: Vec<f32>,
    pub seconds: f64,
}

/// One Cycles session with its scene.
pub struct Renderer {
    raw: *mut ffi::SpcRenderer,
    width: u32,
    height: u32,
}

fn message(buffer: &[c_char]) -> String {
    let bytes: Vec<u8> = buffer.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

impl Renderer {
    pub fn new(settings: &Settings) -> Result<Self, String> {
        let install = CString::new(path_text(&settings.install)).map_err(|e| e.to_string())?;
        let raw_settings = ffi::SpcSettings {
            device: match settings.device {
                Device::Cpu => 0,
                Device::Cuda => 1,
                Device::Optix => 2,
            },
            width: settings.width as c_int,
            height: settings.height as c_int,
            samples: settings.samples as c_int,
            denoise: settings.denoise as c_int,
            install: install.as_ptr(),
        };
        let mut error = [0 as c_char; 512];
        let raw = unsafe { ffi::spc_new(&raw_settings, error.as_mut_ptr(), error.len() as c_int) };
        if raw.is_null() {
            return Err(message(&error));
        }
        Ok(Self { raw, width: settings.width, height: settings.height })
    }

    /// Such as "NVIDIA GeForce RTX 5060 Ti (OPTIX)".
    pub fn device_name(&self) -> String {
        let mut out = [0 as c_char; 256];
        unsafe { ffi::spc_device_name(self.raw, out.as_mut_ptr(), out.len() as c_int) };
        message(&out)
    }

    /// Returns the material's index for `add_mesh`.
    pub fn add_material(&mut self, material: &Material) -> usize {
        unsafe {
            ffi::spc_add_material(
                self.raw,
                material.base_color.as_ptr(),
                material.metallic,
                material.roughness,
                material.emission.as_ptr(),
                material.emission_strength,
            ) as usize
        }
    }

    /// `world` is a column-major 4 × 4 matrix; `object_index` is written to the object-index pass.
    pub fn add_mesh(
        &mut self,
        positions: &[[f32; 3]],
        indices: &[u32],
        smooth: bool,
        material: usize,
        world: &[f32; 16],
        object_index: u32,
    ) {
        unsafe {
            ffi::spc_add_mesh(
                self.raw,
                positions.as_ptr().cast(),
                positions.len() as c_int,
                indices.as_ptr(),
                (indices.len() / 3) as c_int,
                smooth as c_int,
                material as c_int,
                world.as_ptr(),
                object_index as c_int,
            )
        }
    }

    /// A camera placed by `world`, looking down its -Z with +Y up, as glTF's are; `yfov` in radians.
    pub fn set_camera(&mut self, world: &[f32; 16], yfov: f32, near: f32, far: f32) {
        unsafe { ffi::spc_set_camera(self.raw, world.as_ptr(), yfov, near, far) }
    }

    pub fn set_environment(&mut self, color: [f32; 3], strength: f32) {
        unsafe { ffi::spc_set_environment(self.raw, color.as_ptr(), strength) }
    }

    /// `direction` is where the light travels; `angle` is the sun's angular diameter in radians.
    pub fn add_sun(&mut self, direction: [f32; 3], color: [f32; 3], strength: f32, angle: f32) {
        unsafe { ffi::spc_add_sun(self.raw, direction.as_ptr(), color.as_ptr(), strength, angle) }
    }

    pub fn render(&mut self) -> Result<Frame, String> {
        let pixels = (self.width * self.height) as usize;
        let mut frame = Frame {
            width: self.width,
            height: self.height,
            rgba: vec![0.0; pixels * 4],
            depth: vec![0.0; pixels],
            normal: vec![0.0; pixels * 3],
            object_index: vec![0.0; pixels],
            seconds: 0.0,
        };
        let mut error = [0 as c_char; 512];
        let failed = unsafe {
            ffi::spc_render(
                self.raw,
                frame.rgba.as_mut_ptr(),
                frame.depth.as_mut_ptr(),
                frame.normal.as_mut_ptr(),
                frame.object_index.as_mut_ptr(),
                &mut frame.seconds,
                error.as_mut_ptr(),
                error.len() as c_int,
            )
        };
        if failed != 0 { Err(message(&error)) } else { Ok(frame) }
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        unsafe { ffi::spc_free(self.raw) }
    }
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}
