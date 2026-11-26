//! Pen pressure for the proof, read the way 0.1 read it: octotablet bound to the window's Wayland display.

use octotablet::events::{Event, ToolEvent};

pub struct Pen {
    manager: Option<octotablet::Manager>,
    pub error: Option<String>,
}

impl Pen {
    /// # Safety
    /// The window and display behind `handles` must outlive the returned `Pen`.
    pub unsafe fn connect(handles: impl raw_window_handle::HasDisplayHandle + raw_window_handle::HasWindowHandle) -> Self {
        let builder = octotablet::builder::Builder::new().emulate_tool_from_mouse(false);
        match unsafe { builder.build_raw(handles) } {
            Ok(manager) => Self { manager: Some(manager), error: None },
            Err(e) => Self { manager: None, error: Some(e.to_string()) },
        }
    }

    pub fn connected(&self) -> bool {
        self.manager.is_some()
    }

    /// The pressures of every pose read since the last call, from 0 to 1.
    pub fn read(&mut self) -> Vec<f32> {
        let Some(manager) = self.manager.as_mut() else { return Vec::new() };
        let Ok(events) = manager.pump() else { return Vec::new() };
        events
            .into_iter()
            .filter_map(|event| match event {
                Event::Tool { event: ToolEvent::Pose(pose), .. } => pose.pressure.get().filter(|p| p.is_finite()),
                _ => None,
            })
            .collect()
    }
}
