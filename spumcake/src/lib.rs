//! Spumcake for Desktop: the frame, its documents, panels and side views, the open scene, and the viewport.
//! `main.rs` runs it on Bevy; the tests drive the frame headless with egui_kittest.

pub use bevy_egui::egui;

pub mod documents;
pub mod frame;
pub mod panels;
pub mod scene;
pub mod studio;
pub mod viewport;

use frame::{Command, Frame, RailPopup, Shortcut};
use std::cell::RefCell;
use std::rc::Rc;

/// The app's own commands, for the frame's menus. Those whose features arrive later are shown disabled.
pub fn app_commands() -> Vec<Command> {
    use egui::Key;
    vec![
        Command::new("file.new_clip", "New Clip", "File", 0).shortcut(Shortcut::ctrl(Key::N)),
        Command::new("file.open_folder", "Open Folder…", "File", 1).shortcut(Shortcut::ctrl(Key::O)),
        Command::new("file.add_folder", "Add Folder to Scene…", "File", 1),
        Command::new("file.open_scene", "Open Scene…", "File", 1).shortcut(Shortcut::ctrl_shift(Key::O)),
        Command::new("file.save_scene", "Save Scene", "File", 2).shortcut(Shortcut::ctrl(Key::S)),
        Command::new("file.save_scene_as", "Save Scene As…", "File", 2).shortcut(Shortcut::ctrl_shift(Key::S)),
        Command::new("file.set_library", "Set Library Folder…", "File", 2),
        Command::new("file.close_scene", "Close Scene", "File", 3),
        Command::new("file.quit", "Quit", "File", 4).shortcut(Shortcut::ctrl(Key::Q)),
        Command::new("edit.undo", "Undo", "Edit", 0).shortcut(Shortcut::ctrl(Key::Z)).later(),
        Command::new("edit.redo", "Redo", "Edit", 0).shortcut(Shortcut::ctrl_shift(Key::Z)).later(),
        Command::new("assistant.new_session", "New Session", "Assistant", 0).later(),
        Command::new("assistant.ask", "Ask the Assistant", "Assistant", 0).later(),
        Command::new("help.documentation", "Documentation", "Help", 1).later(),
        Command::new("help.check_updates", "Check for Updates…", "Help", 2).later(),
        Command::new("help.about", "About Spumcake for Desktop", "Help", 2),
    ]
}

/// A note in the status bar, such as settings that could not be read.
pub struct Note(pub Rc<RefCell<Option<String>>>);

impl frame::StatusItem for Note {
    fn text(&self) -> String {
        self.0.borrow().clone().unwrap_or_default()
    }
}

/// The frame with everything 0.2 registers into it, and the scene's master timeline open.
pub fn frame_for(scene: scene::Shared, note: Rc<RefCell<Option<String>>>) -> Frame {
    let mut frame = Frame::new();
    for command in app_commands() {
        frame.registry.add(command);
    }
    documents::register(&mut frame.registry);
    frame.add_view(Box::new(panels::Explorer::new(scene.clone())));
    frame.add_view(Box::new(panels::Library::new(scene.clone())));
    frame.add_view(Box::new(panels::Placeholder { id: "scene_recipe", title: "Scene recipe", icon: "task-list", line: "The scene recipe arrives with the assistant." }));
    frame.add_view(Box::new(panels::Placeholder { id: "sessions", title: "Sessions", icon: "chat-lines", line: "Sessions arrive with the assistant." }));
    frame.add_view(Box::new(panels::Placeholder { id: "jobs", title: "Jobs", icon: "list", line: "No jobs running." }));
    frame.add_popup(RailPopup { id: "usage", title: "Usage", icon: "circle", note: Some("No spending yet.".into()), commands: vec![] });
    frame.add_popup(RailPopup { id: "help", title: "Help", icon: "help-circle", note: None, commands: vec!["help.keyboard_shortcuts", "help.documentation", "help.about"] });
    frame.add_popup(RailPopup {
        id: "manage",
        title: "Manage",
        icon: "settings",
        note: None,
        commands: vec![
            "view.command_palette",
            "edit.settings",
            "help.keyboard_shortcuts",
            "view.theme.dark",
            "view.theme.light",
            "view.scale.90",
            "view.scale.100",
            "view.scale.125",
            "view.scale.150",
            "help.check_updates",
        ],
    });
    frame.add_panel(Box::new(panels::Assistant));
    frame.add_panel(Box::new(panels::Properties));
    frame.add_panel(Box::new(panels::Info));
    frame.add_panel(Box::new(panels::Timeline::default()));
    frame.add_status_item(Box::new(Note(note)));
    frame.add_status_item(Box::new(panels::Jobs));
    frame.add_status_item(Box::new(panels::AssistantState));
    frame.open(Box::new(documents::MasterTimeline { scene: scene.clone() }));
    frame.set_title(&scene.borrow().name());
    frame
}
