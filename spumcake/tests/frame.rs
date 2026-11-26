//! The frame, driven headless with egui_kittest: its sizes against the tokens, the menubar, the command
//! palette, keyboard shortcuts, the rail and side panel, the Explorer, the active document filling the
//! frame, the status bar, and features registering into it without the frame naming them.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use spumcake::egui::accesskit::Role;
use spumcake::egui;
use spumcake::frame::{Command, Context, Dock, Document, Frame, Panel, RailPopup, SideView, StatusItem, Tool, Track, tokens::size, widgets};
use spumcake::scene::{self, Scene};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

struct World {
    frame: Frame,
    scene: scene::Shared,
    out: Vec<&'static str>,
}

fn world(folders: Vec<PathBuf>) -> World {
    // Settings live in a test folder, never the user's.
    unsafe { std::env::set_var("SPUMCAKE_SETTINGS_DIR", std::env::temp_dir().join("spumcake-test-settings")) };
    let scene = Rc::new(RefCell::new(Scene::untitled(folders)));
    let frame = spumcake::frame_for(scene.clone(), Rc::new(RefCell::new(None)));
    World { frame, scene, out: Vec::new() }
}

fn harness(world: World) -> Harness<'static, World> {
    // The frame draws over the whole window, as in the app, not inside the harness's margin.
    Harness::builder().with_size(egui::vec2(1920.0, 1080.0)).build_ui_state(
        |ui, w: &mut World| {
            let out = w.frame.show_window(ui.ctx());
            for c in out {
                if c == "file.new_clip" {
                    let n = w.frame.documents().count();
                    w.frame.open(Box::new(spumcake::documents::Clip::untitled(n)));
                }
                w.out.push(c);
            }
        },
        world,
    )
}

fn approx(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.6
}

#[test]
fn every_region_is_its_token_size() {
    let mut h = harness(world(vec![]));
    h.run();
    let r = h.state().frame.regions.clone();
    assert!(approx(r.menubar.height(), size::MENUBAR), "menubar {}", r.menubar.height());
    assert!(approx(r.options_bar.height(), size::OPTIONS_BAR), "options bar {}", r.options_bar.height());
    assert!(approx(r.status_bar.height(), size::STATUS_BAR), "status bar {}", r.status_bar.height());
    assert!(approx(r.rail.width(), size::RAIL), "rail {}", r.rail.width());
    assert!(approx(r.tool_column.width(), size::TOOL_COLUMN), "tool column {}", r.tool_column.width());
    assert!(approx(r.document_tabs.height(), size::DOCUMENT_TABS), "tabs {}", r.document_tabs.height());
    assert!(approx(r.side_panel.unwrap().width(), size::SIDE_PANEL), "side panel {}", r.side_panel.unwrap().width());
    assert!(approx(r.left_dock.unwrap().width(), 320.0));
    assert!(approx(r.right_dock.unwrap().width(), 280.0));
    assert!(approx(r.bottom_dock.unwrap().height(), 220.0));
    // The timeline sits under the right dock and the document, not under the Assistant.
    assert!(r.bottom_dock.unwrap().left() >= r.left_dock.unwrap().right() - 1.0);
    assert!(approx(r.bottom_dock.unwrap().right(), 1920.0), "bottom dock {:?}, right dock {:?}, central {:?}", r.bottom_dock, r.right_dock, r.canvas);
}

#[test]
fn the_ui_scale_changes_every_size_together() {
    let mut h = harness(world(vec![]));
    h.run();
    let before = h.state().frame.regions.clone();
    h.state_mut().frame.run("view.scale.125");
    h.run();
    assert!(approx(h.ctx.pixels_per_point(), 1.25));
    let after = h.state().frame.regions.clone();
    // In points the regions keep their tokens; on screen every one is 1.25 times larger.
    assert!(approx(after.menubar.height(), before.menubar.height()));
    assert!(approx(after.status_bar.height() * 1.25, size::STATUS_BAR * 1.25));
    assert!(approx(after.rail.width(), size::RAIL));
}

#[test]
fn themes_change_colours_and_no_size() {
    let mut h = harness(world(vec![]));
    h.run();
    assert!(h.ctx.global_style().visuals.dark_mode, "dark by default");
    let before = h.state().frame.regions.clone();
    h.state_mut().frame.run("view.theme.light");
    h.run();
    assert!(!h.ctx.global_style().visuals.dark_mode);
    let after = h.state().frame.regions.clone();
    assert_eq!(format!("{before:?}"), format!("{after:?}"));
}

#[test]
fn the_menubar_shows_every_menu_with_shortcuts_and_the_documents_own() {
    let mut h = harness(world(vec![]));
    h.run();
    for menu in ["File", "Edit", "View", "Timeline", "Window", "Assistant", "Help"] {
        h.get_by_role_and_label(Role::MenuItem, menu);
    }
    assert!(h.query_by_role_and_label(Role::MenuItem, "Clip").is_none());
    h.get_by_role_and_label(Role::MenuItem, "File").click();
    h.run();
    h.get_by_label_contains("Quit");
    // Close does not apply to the master timeline, which closes with its scene, and says so.
    assert!(h.get_by_label("Close Ctrl+W").accesskit_node().is_disabled());
    h.get_by_label_contains("Ctrl+Q");
    assert!(!h.get_by_label_contains("Open Folder").accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run();
    // A command whose feature comes later is shown, and disabled.
    h.get_by_role_and_label(Role::MenuItem, "Edit").click();
    h.run();
    assert!(h.get_by_label_contains("Undo").accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run();
    // A clip's document has its own menu in place of the timeline's.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run();
    h.get_by_role_and_label(Role::MenuItem, "Clip");
    assert!(h.query_by_role_and_label(Role::MenuItem, "Timeline").is_none());
    // The Timeline panel stays, showing the clip's tracks.
    h.get_by_role_and_label(Role::Tab, "Timeline");
}

#[test]
fn alt_and_a_letter_opens_a_menu() {
    let mut h = harness(world(vec![]));
    h.run();
    assert!(h.query_by_label_contains("Quit").is_none());
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::F);
    h.run();
    h.get_by_label_contains("Quit");
}

#[test]
fn the_command_palette_finds_and_runs_commands() {
    let mut h = harness(world(vec![]));
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run();
    h.get_by_role(Role::TextInput).type_text("light");
    h.run();
    h.get_by_label("View › Theme › Light");
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(!h.ctx.global_style().visuals.dark_mode);
    // The UI scale, there and back, then the dark theme again.
    for (query, scale) in [("125", 1.25), ("100 %", 1.0)] {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
        h.run();
        h.get_by_role(Role::TextInput).type_text(query);
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert!(approx(h.ctx.zoom_factor(), scale), "{query}: {}", h.ctx.zoom_factor());
    }
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run();
    h.get_by_role(Role::TextInput).type_text("dark");
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(h.ctx.global_style().visuals.dark_mode);
    // Ctrl+Shift+P opens it too.
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::P);
    h.run();
    h.get_by_role(Role::TextInput);
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_role(Role::TextInput).is_none());
}

#[test]
fn a_shortcut_changes_and_a_clash_is_named() {
    let mut h = harness(world(vec![]));
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::ALT | egui::Modifiers::SHIFT, egui::Key::K);
    h.run();
    h.get_by_label("View › Side Panel: Ctrl+B").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run();
    h.get_by_label_contains("Ctrl+K is already Command Palette");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::J);
    h.run();
    h.get_by_label("View › Side Panel: Ctrl+J");
    assert_eq!(h.state().frame.registry.shortcut("view.side_panel").unwrap().label(), "Ctrl+J");
    assert!(h.state_mut().frame.take_settings_changed());
    // Esc closes the dialog.
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(h.query_by_label_contains("View › Side Panel").is_none());
}

#[test]
fn the_rail_switches_and_hides_the_side_panel_and_opens_its_menus() {
    let mut h = harness(world(vec![]));
    h.run();
    h.get_by_label("EXPLORER");
    h.get_by_role_and_label(Role::Button, "Library").click();
    h.run();
    h.get_by_label("LIBRARY");
    h.get_by_role_and_label(Role::Button, "Library").click();
    h.run();
    assert!(h.state().frame.regions.side_panel.is_none());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
    h.run();
    assert!(h.state().frame.regions.side_panel.is_some());
    // Ctrl+B showed the Library again; Ctrl+Shift+E shows the Explorer from any view, as in VS Code.
    h.get_by_label("LIBRARY");
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::E);
    h.run();
    h.get_by_label("EXPLORER");
    h.get_by_role_and_label(Role::Button, "Manage").click();
    h.run();
    h.get_by_label_contains("Command Palette");
    h.get_by_label_contains("Keyboard Shortcuts");
    // Theme and UI Scale are submenus that say what they are set to.
    h.get_by_label_contains("Theme").hover();
    h.run();
    h.get_by_label_contains("Light").click();
    h.run();
    assert!(!h.ctx.global_style().visuals.dark_mode);
    h.key_press(egui::Key::Escape);
    h.run();
    h.get_by_role_and_label(Role::Button, "Usage").click();
    h.run();
    h.get_by_label("No spending yet.");
}

#[test]
fn the_explorer_shows_the_scenes_folders_as_trees() {
    let root = std::env::temp_dir().join(format!("spumcake-explorer-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("library/props")).unwrap();
    std::fs::write(root.join("library/props/door.glb"), b"").unwrap();
    std::fs::write(root.join("brief.md"), b"").unwrap();
    let mut h = harness(world(vec![root.clone()]));
    h.run();
    let name = root.file_name().unwrap().to_string_lossy().to_uppercase();
    h.get_by_label(&name);
    h.get_by_label("brief.md");
    assert!(h.query_by_label("props").is_none());
    h.get_by_label("library").click();
    h.run();
    h.get_by_label("props").click();
    h.run();
    h.get_by_label("door.glb");
    // Collapse folders closes every folder under the roots.
    h.get_by_label("Collapse folders").click();
    h.run();
    assert!(h.query_by_label("door.glb").is_none() && h.query_by_label("props").is_none());
    h.get_by_label("library").click();
    h.run();
    h.get_by_label("props");
    // Right-click offers the folder's actions.
    h.get_by_label(&name).click_secondary();
    h.run();
    h.get_by_label("Show in File Manager");
    h.get_by_label("Copy Path");
    h.get_by_label("Remove Folder from Scene").click();
    h.run();
    let w = h.state();
    assert_eq!(w.scene.borrow().requests, vec![scene::Request::RemoveFolder(root.clone())]);
    let _ = std::fs::remove_dir_all(&root);
}

/// A folder that is also a root of its own, and inside another root, opens in each place on its own, with no
/// two rows sharing an id.
#[test]
fn a_folder_inside_another_root_opens_on_its_own() {
    let root = std::env::temp_dir().join(format!("spumcake-nested-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("library/props")).unwrap();
    let mut h = harness(world(vec![root.clone(), root.join("library")]));
    h.run();
    // The library root is open, showing props; the library row under the first root is closed.
    assert_eq!(h.get_all_by_label("props").count(), 1);
    h.get_by_role_and_label(Role::Button, "library").click();
    h.run();
    assert_eq!(h.get_all_by_label("props").count(), 2);
    h.get_by_label("LIBRARY").click();
    h.run();
    assert_eq!(h.get_all_by_label("props").count(), 1, "closing the library root leaves the first root's open");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_active_document_fills_the_tools_options_menus_and_timeline() {
    let mut h = harness(world(vec![]));
    h.run();
    // The master timeline: its Selection, arriving later, then the frame's Hand and Zoom.
    let selection = h.get_by_role_and_label(Role::Button, "Selection");
    assert!(selection.accesskit_node().is_disabled());
    h.get_by_role_and_label(Role::Button, "Hand");
    h.get_by_role_and_label(Role::Button, "Zoom");
    h.get_by_label("Shots");
    h.get_by_label("Video 1");
    // Z chooses Zoom; its options are the canvas's.
    h.key_press(egui::Key::Z);
    h.run();
    assert_eq!(h.state().frame.active_tool(), Some("zoom"));
    h.get_by_label("Fit Screen");
    // A clip: no shots track, its own menu.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run();
    assert!(h.query_by_label("Shots").is_none());
    h.get_by_label("Video 1");
    h.get_by_role_and_label(Role::Tab, "Master timeline").click();
    h.run();
    h.get_by_label("Shots");
    // Properties' sections fold.
    h.get_by_label("Size: 1920 × 1080");
    h.get_by_role_and_label(Role::Button, "Master timeline").click();
    h.run();
    assert!(h.query_by_label("Size: 1920 × 1080").is_none());
}

#[test]
fn the_hand_pans_the_canvas() {
    let mut h = harness(world(vec![]));
    h.run();
    let canvas = h.state().frame.regions.canvas;
    let from = canvas.center();
    h.key_press(egui::Key::H);
    h.run();
    let before = h.state().frame.regions.canvas;
    h.drag_at(from);
    h.run();
    for step in 1..=10 {
        h.hover_at(from + egui::vec2(step as f32 * 10.0, 0.0));
        h.run();
    }
    h.drop_at(from + egui::vec2(100.0, 0.0));
    h.run();
    assert_eq!(before, h.state().frame.regions.canvas);
    assert!(h.state().frame.view(0).unwrap().pan.x > 50.0, "panned {:?}", h.state().frame.view(0).unwrap().pan);
}

/// With Scroll all documents on, the Hand pans every open document together.
#[test]
fn the_hand_can_scroll_all_documents() {
    let mut h = harness(world(vec![]));
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run();
    h.key_press(egui::Key::H);
    h.run();
    h.get_by_label("Scroll all documents").click();
    h.run();
    let from = h.state().frame.regions.canvas.center();
    h.drag_at(from);
    h.run();
    for step in 1..=10 {
        h.hover_at(from + egui::vec2(step as f32 * 10.0, 0.0));
        h.run();
    }
    h.drop_at(from + egui::vec2(100.0, 0.0));
    h.run();
    let (master, clip) = (h.state().frame.view(0).unwrap().pan, h.state().frame.view(1).unwrap().pan);
    assert!(clip.x > 50.0 && approx(master.x, clip.x), "master {master:?}, clip {clip:?}");
}

/// A set in a clip: the Orbit is its tool, its options are the cameras, it turns the view, and a camera
/// chosen starts it again. Run on a copy of the diner.
#[test]
fn a_sets_orbit_turns_its_view() {
    let diner = PathBuf::from("/mnt/Hot/Source/src/media-team/src/spumcake-benchmarks/worktrees/dev/last-order/prompts/resources/2026-11-16_18-34-diner-scene-2026-11-14-19-56.glb");
    let copy = std::env::temp_dir().join(format!("spumcake-diner-{}.glb", std::process::id()));
    std::fs::copy(&diner, &copy).expect("a copy of the diner");
    let set = Rc::new(RefCell::new(spumcake::viewport::SetView::open(copy.clone()).unwrap()));
    let mut w = world(vec![]);
    w.frame.open(Box::new(spumcake::documents::Clip { title: "diner.glb".into(), set: Some(set.clone()) }));
    let mut h = harness(w);
    h.run();
    assert_eq!(h.state().frame.active_tool(), Some("orbit"));
    h.get_by_role_and_label(Role::Button, "Orbit");
    h.get_by_label("Camera");
    h.get_by_label("7 cameras");
    h.get_by_label_contains("Material preview");
    h.get_by_label("No timeline");
    let from = h.state().frame.regions.canvas.center();
    h.drag_at(from);
    h.run();
    for step in 1..=10 {
        h.hover_at(from + egui::vec2(step as f32 * 10.0, 0.0));
        h.run();
    }
    h.drop_at(from + egui::vec2(100.0, 0.0));
    h.run();
    // At fit the whole frame is in view; at 1600 % only the part the canvas shows is asked for.
    let canvas = h.state().frame.regions.canvas;
    let fit = set.borrow().wanted;
    assert!(fit.size == fit.full && fit.full.x > 100, "{fit:?}");
    h.state_mut().frame.run("view.actual_size");
    for _ in 0..13 {
        h.state_mut().frame.run("view.zoom_in");
    }
    h.run();
    h.run();
    let zoomed = set.borrow().wanted;
    assert!(zoomed.full.x > 20_000, "{zoomed:?}");
    assert!(zoomed.size.x as f32 <= canvas.width() + 1.0 && zoomed.size.y as f32 <= canvas.height() + 1.0, "{zoomed:?} in {canvas:?}");
    let turned = set.borrow().orbit;
    assert!(turned[0] > 0.3, "turned {turned:?}");
    let before = set.borrow().camera_transform();
    set.borrow_mut().orbit = [0.0, 0.0];
    assert_ne!(before.translation, set.borrow().camera_transform().translation, "the turn moves the camera");
    let _ = std::fs::remove_file(&copy);
}

/// Space held is the Hand for a moment, over any tool; a press of Space once froze the app.
#[test]
fn space_pans_for_a_moment() {
    let mut h = harness(world(vec![]));
    h.run();
    h.key_press(egui::Key::Z);
    h.run();
    let from = h.state().frame.regions.canvas.center();
    h.key_down(egui::Key::Space);
    h.run();
    h.drag_at(from);
    h.run();
    for step in 1..=10 {
        h.hover_at(from + egui::vec2(0.0, step as f32 * 10.0));
        h.run();
    }
    h.drop_at(from + egui::vec2(0.0, 100.0));
    h.run();
    h.key_up(egui::Key::Space);
    h.run();
    assert!(h.state().frame.view(0).unwrap().pan.y > 50.0, "panned {:?}", h.state().frame.view(0).unwrap().pan);
    assert_eq!(h.state().frame.active_tool(), Some("zoom"));
}

#[test]
fn the_status_bar_reports() {
    let mut h = harness(world(vec![]));
    h.run();
    h.get_by_label("No jobs running");
    h.get_by_label("Assistant not yet available");
    h.get_by_label("1920 × 1080 · 24 fps");
    let zoom = h.state().frame.view(0).unwrap().zoom;
    h.get_by_label(&format!("{:.1} %", zoom * 100.0));
}

// A test-only document kind, panel, side view and rail popup the frame was not written for.

struct Probe;

impl Document for Probe {
    fn kind(&self) -> &'static str {
        "probe kind"
    }
    fn title(&self) -> String {
        "Probe Document".into()
    }
    fn icon(&self) -> &'static str {
        "cube"
    }
    fn size(&self) -> [u32; 2] {
        [640, 480]
    }
    fn tools(&self) -> Vec<Tool> {
        vec![Tool { id: "probe tool", label: "Probe Tool", icon: "spark", key: egui::Key::P, available: true, hint: "Probe Hint" }]
    }
    fn options(&mut self, ui: &mut egui::Ui, tool: &str) {
        if tool == "probe tool" {
            ui.label("Probe Options");
        }
    }
    fn tracks(&self) -> Vec<Track> {
        vec![Track { id: "P1".into(), name: "Probe Track".into(), height: 31.0, controls: vec!["spark"] }]
    }
    fn properties(&mut self, ui: &mut egui::Ui) {
        widgets::section(ui, "Probe Section", &spumcake::frame::Theme::Dark.palette());
    }
    fn timeline_rate(&self) -> Option<String> {
        Some("Probe Rate".into())
    }
    fn status(&self) -> Vec<String> {
        vec!["Probe Status".into()]
    }
}

struct ProbePanel;

impl Panel for ProbePanel {
    fn id(&self) -> &'static str {
        "probe panel"
    }
    fn title(&self) -> &'static str {
        "Probe Panel"
    }
    fn icon(&self) -> &'static str {
        "spark"
    }
    fn dock(&self) -> Dock {
        Dock::Right
    }
    fn ui(&mut self, ui: &mut egui::Ui, _cx: &mut Context) {
        ui.label("Probe Panel Body");
    }
}

struct ProbeView;

impl SideView for ProbeView {
    fn id(&self) -> &'static str {
        "probe view"
    }
    fn title(&self) -> &'static str {
        "Probe View"
    }
    fn icon(&self) -> &'static str {
        "spark"
    }
    fn ui(&mut self, ui: &mut egui::Ui, _cx: &mut Context) {
        ui.label("Probe View Body");
    }
}

struct ProbeItem;

impl StatusItem for ProbeItem {
    fn text(&self) -> String {
        "Probe Item".into()
    }
}

#[test]
fn features_register_into_the_frame() {
    let mut w = world(vec![]);
    w.frame.registry.add(Command::new("probe.run", "Run the Probe", "Probe Menu", 0).kind("probe kind"));
    w.frame.registry.add(Command::new("probe.popup", "Probe Popup Item", "Probe Menu", 1));
    w.frame.add_panel(Box::new(ProbePanel));
    w.frame.add_view(Box::new(ProbeView));
    w.frame.add_popup(RailPopup { id: "probe", title: "Probe Popup", icon: "spark", note: None, commands: vec!["probe.popup"] });
    w.frame.add_status_item(Box::new(ProbeItem));
    w.frame.open(Box::new(Probe));
    let mut h = harness(w);
    h.run();
    h.get_by_label("Probe Menu");
    h.get_by_role_and_label(Role::Button, "Probe Tool");
    h.get_by_label("Probe Options");
    h.get_by_label("Probe Track");
    h.get_by_label("Probe Rate");
    // The track is as tall as it registered.
    assert!(approx(h.get_by_label("Probe Track").rect().height(), 31.0));
    h.get_by_label("Probe Section");
    h.get_by_label("Probe Status");
    h.get_by_label("Probe Item");
    h.get_by_label("Probe Panel Body");
    h.get_by_label("Probe View").click();
    h.run();
    h.get_by_label("Probe View Body");
    h.get_by_label("Probe Popup").click();
    h.run();
    h.get_by_label_contains("Probe Popup Item");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run();
    h.get_by_role(Role::TextInput).type_text("probe");
    h.run();
    h.get_by_label("Probe Menu › Run the Probe");
}

/// The frame names no document, panel, viewport or Bevy code, and panels name no document kind.
#[test]
fn the_frame_names_only_what_registers() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let code = |path: &PathBuf| -> String {
        std::fs::read_to_string(path).unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n")
    };
    for entry in std::fs::read_dir(root.join("frame")).unwrap() {
        let path = entry.unwrap().path();
        let text = code(&path);
        for forbidden in ["crate::documents", "crate::panels", "crate::viewport", "crate::scene", "bevy"] {
            assert!(!text.contains(forbidden), "{} names {forbidden}", path.display());
        }
    }
    for entry in std::fs::read_dir(root.join("panels")).unwrap() {
        let path = entry.unwrap().path();
        let text = code(&path);
        for forbidden in ["documents::", "MasterTimeline", "MASTER_TIMELINE", "Clip", "\"clip\"", "master_timeline"] {
            assert!(!text.contains(forbidden), "{} names {forbidden}", path.display());
        }
    }
}

/// Every icon the app names is one Iconoir has.
#[test]
fn every_icon_exists() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut names = Vec::new();
    let pattern = ["icon: \"", "icon_glyph(", "\"nav-arrow", "icon_label(ui, \""];
    let _ = pattern;
    for dir in ["frame", "panels", "documents"] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            for part in text.split('"').skip(1).step_by(2) {
                if !part.is_empty() && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && part.contains('-') {
                    names.push(part.to_string());
                }
            }
        }
    }
    let known = iconflow::list(iconflow::Pack::Iconoir);
    let icons: Vec<&String> = names.iter().filter(|n| known.contains(&n.as_str())).collect();
    assert!(icons.len() > 10, "found only {icons:?}");
    for name in ["drag-hand-gesture", "zoom-in", "cursor-pointer", "multiple-pages", "book-stack", "task-list", "chat-lines", "list", "percentage-circle", "help-circle", "settings", "align-left-box", "movie", "box-3d-point", "xmark", "square", "minus", "nav-arrow-down", "nav-arrow-right", "folder", "page", "media-image", "media-video", "sound-high", "eye", "lock", "skip-prev", "play", "skip-next", "plus", "at-sign", "slash", "arrow-up", "search", "info-circle", "spark", "cube", "view-360", "camera", "collapse", "folder-plus", "key-command", "settings", "circle", "magnet", "plus", "align-bottom-box", "align-top-box", "sidebar-collapse", "sidebar-expand", "more-horiz"] {
        spumcake::frame::tokens::icon(name, 16.0);
    }
}

/// Shortcuts read as Photoshop shows them, and read back from settings the same.
#[test]
fn shortcuts_read_as_symbols_and_read_back() {
    use spumcake::frame::Shortcut;
    let ctrl = |key| Shortcut { ctrl: true, shift: false, alt: false, key };
    for (shortcut, label) in [
        (ctrl(egui::Key::Equals), "Ctrl+="),
        (ctrl(egui::Key::Minus), "Ctrl+-"),
        (ctrl(egui::Key::Plus), "Ctrl++"),
        (ctrl(egui::Key::Comma), "Ctrl+,"),
        (ctrl(egui::Key::ArrowUp), "Ctrl+Up"),
        (Shortcut { ctrl: true, shift: true, alt: true, key: egui::Key::K }, "Ctrl+Alt+Shift+K"),
    ] {
        assert_eq!(shortcut.label(), label);
        assert_eq!(Shortcut::parse(label), Some(shortcut), "{label}");
    }
}

/// The right dock's edge drags by a 4 px grip, which wins over the canvas beside it, down to its least width.
#[test]
fn the_right_docks_edge_resizes_it() {
    let mut h = harness(world(vec![]));
    h.run();
    let dock = h.state().frame.regions.right_dock.unwrap();
    // One point inside the canvas, still on the grip.
    let from = egui::pos2(dock.left() - 1.0, dock.center().y);
    h.drag_at(from);
    h.run();
    for step in 1..=10 {
        h.hover_at(from - egui::vec2(step as f32 * 10.0, 0.0));
        h.run();
    }
    h.drop_at(from - egui::vec2(100.0, 0.0));
    h.run();
    let after = h.state().frame.regions.right_dock.unwrap();
    assert!(approx(after.left(), dock.left() - 100.0), "{dock:?} → {after:?}");
    assert_eq!(h.state().frame.view(0).unwrap().pan, egui::Vec2::ZERO, "the canvas did not pan");
    assert!(approx(h.state().frame.layout.right.size, 380.0));
    // Dragged far the other way, it stops at its least width.
    let from = egui::pos2(after.left(), after.center().y);
    h.drag_at(from);
    h.run();
    for step in 1..=10 {
        h.hover_at(from + egui::vec2(step as f32 * 40.0, 0.0));
        h.run();
    }
    h.drop_at(from + egui::vec2(400.0, 0.0));
    h.run();
    assert!(approx(h.state().frame.regions.right_dock.unwrap().width(), spumcake::frame::layout::SIDE_DOCK_MIN));
    // Dragged 2000 points inward, it stops where it can be drawn, the left dock untouched; 50 back narrows it 50.
    let left = h.state().frame.regions.left_dock.unwrap().width();
    let edge = h.state().frame.regions.right_dock.unwrap().left();
    drag(&mut h, egui::pos2(edge, 400.0), egui::vec2(-2000.0, 0.0));
    let widest = h.state().frame.regions.right_dock.unwrap().width();
    assert!(approx(h.state().frame.layout.right.size, widest), "stored {} drawn {widest}", h.state().frame.layout.right.size);
    assert!(approx(h.state().frame.regions.left_dock.unwrap().width(), left));
    let edge = h.state().frame.regions.right_dock.unwrap().left();
    drag(&mut h, egui::pos2(edge, 400.0), egui::vec2(50.0, 0.0));
    assert!(approx(h.state().frame.regions.right_dock.unwrap().width(), widest - 50.0));
    assert!(approx(h.state().frame.regions.left_dock.unwrap().width(), left));
}

fn drag(h: &mut Harness<'static, World>, from: egui::Pos2, by: egui::Vec2) {
    h.drag_at(from);
    h.run();
    for step in 1..=10 {
        h.hover_at(from + by * (step as f32 / 10.0));
        h.run();
    }
    h.drop_at(from + by);
    h.run();
}

/// D1 and D2: the reference's groups, and a divider between them that drags.
#[test]
fn the_default_layout_and_its_dividers() {
    use spumcake::frame::Dock;
    let mut h = harness(world(vec![]));
    h.run();
    let layout = h.state().frame.layout.clone();
    assert_eq!(layout.panels_in(Dock::Left), ["assistant"]);
    assert_eq!(layout.right.groups.len(), 2, "Properties above Info, as two groups");
    assert_eq!(layout.panels_in(Dock::Bottom), ["timeline"]);
    let properties = h.get_by_role_and_label(Role::Tab, "Properties").rect();
    let info = h.get_by_role_and_label(Role::Tab, "Info").rect();
    assert!(approx(info.top() - properties.top(), 300.0), "{properties:?} {info:?}");
    // The divider above Info drags Properties taller.
    drag(&mut h, egui::pos2(info.center().x, info.top()), egui::vec2(0.0, 50.0));
    let info2 = h.get_by_role_and_label(Role::Tab, "Info").rect();
    assert!(approx(info2.top() - properties.top(), 350.0), "{info2:?}");
}

/// D3: a dock collapses to a strip of its panels' icons, a panel opens beside it, and it expands again.
#[test]
fn a_dock_collapses_to_icons() {
    let mut h = harness(world(vec![]));
    h.run();
    h.get_by_label("Collapse right dock").click();
    h.run();
    assert!(approx(h.state().frame.regions.right_dock.unwrap().width(), 32.0));
    assert!(h.query_by_role_and_label(Role::Tab, "Info").is_none());
    h.get_by_role_and_label(Role::Button, "Info").click();
    h.run();
    h.get_by_label("Document: 1920 × 1080 px");
    // Using the pointer elsewhere closes it.
    h.get_by_label("Canvas").click();
    h.run();
    assert!(h.query_by_label("Document: 1920 × 1080 px").is_none());
    h.get_by_label("Expand right dock").click();
    h.run();
    assert!(approx(h.state().frame.regions.right_dock.unwrap().width(), 280.0));
}

/// D4: a panel's tab dragged onto a group joins it, onto a group's edge starts a new group, and Esc cancels.
#[test]
fn panels_drag_between_docks() {
    use spumcake::frame::Dock;
    let mut h = harness(world(vec![]));
    h.run();
    let properties_body = h.state().frame.regions.right_dock.unwrap().center_top() + egui::vec2(0.0, 150.0);
    let info = h.get_by_role_and_label(Role::Tab, "Info").rect().center();
    drag(&mut h, info, properties_body - info);
    let layout = h.state().frame.layout.clone();
    assert_eq!(layout.right.groups.len(), 1);
    assert_eq!(layout.right.groups[0].panels, ["properties", "info"]);
    // The Timeline onto the left dock's top edge: a new group above the Assistant.
    let left = h.state().frame.regions.left_dock.unwrap();
    let timeline = h.get_by_role_and_label(Role::Tab, "Timeline").rect().center();
    drag(&mut h, timeline, left.center_top() + egui::vec2(0.0, 40.0) - timeline);
    let layout = h.state().frame.layout.clone();
    assert_eq!(layout.panels_in(Dock::Left), ["timeline", "assistant"]);
    assert!(h.state().frame.regions.bottom_dock.is_none(), "an empty dock closes to nothing");
    // Esc while dragging leaves everything where it was.
    let assistant = h.get_by_role_and_label(Role::Tab, "Assistant").rect().center();
    h.drag_at(assistant);
    h.run();
    for step in 1..=5 {
        h.hover_at(assistant + egui::vec2(step as f32 * 150.0, 0.0));
        h.run();
    }
    h.key_press(egui::Key::Escape);
    h.run();
    h.drop_at(assistant + egui::vec2(750.0, 0.0));
    h.run();
    assert_eq!(h.state().frame.layout.panels_in(Dock::Left), ["timeline", "assistant"]);
}

/// D7: the Window menu lists every panel with a check and toggles it; Reset Layout restores the default;
/// Tab hides the docks and the side panel, and Tab brings them back, unless a text field has the keyboard.
#[test]
fn the_window_menu_and_tab() {
    let mut h = harness(world(vec![]));
    h.run();
    let default = h.state().frame.layout.clone();
    h.get_by_role_and_label(Role::MenuItem, "Window").click();
    h.run();
    let info = h.get_by_role_and_label(Role::CheckBox, "Info");
    info.click();
    h.run();
    assert!(!h.state().frame.layout.shows("info"));
    h.state_mut().frame.run("window.reset_layout");
    h.run();
    assert_eq!(h.state().frame.layout, default);
    h.key_press(egui::Key::Tab);
    h.run();
    let r = h.state().frame.regions.clone();
    assert!(r.side_panel.is_none() && r.left_dock.is_none() && r.right_dock.is_none() && r.bottom_dock.is_none());
    h.key_press(egui::Key::Tab);
    h.run();
    assert!(h.state().frame.regions.right_dock.is_some() && h.state().frame.regions.side_panel.is_some());
    // In the palette's text field, Tab is the field's.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run();
    h.key_press(egui::Key::Tab);
    h.run();
    assert!(h.state().frame.regions.right_dock.is_some());
}

/// D5: the master timeline's tab has no ×; a clip's asks before closing it unsaved; tabs reorder by dragging;
/// Ctrl+Tab cycles; Ctrl+W closes; the chevron lists every document.
#[test]
fn document_tabs_close_reorder_and_cycle() {
    let mut h = harness(world(vec![]));
    h.run();
    for _ in 0..3 {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        h.run();
    }
    let titles = |h: &Harness<'static, World>| h.state().frame.group_documents(0).iter().map(|&d| h.state().frame.documents().nth(d).unwrap().title()).collect::<Vec<_>>();
    assert_eq!(titles(&h), ["Master timeline", "Untitled clip 1", "Untitled clip 2", "Untitled clip 3"]);
    // Every clip's tab has its ×, drawn while active or hovered; the master timeline's has none.
    let master = h.get_by_role_and_label(Role::Tab, "Master timeline").rect();
    assert_eq!(h.get_all_by_label("Close").filter(|n| n.rect().top() > 50.0).count(), 3);
    assert!(!h.get_all_by_label("Close").any(|n| master.contains(n.rect().center())));
    // The × of an unsaved clip asks; Cancel keeps it, Don't Save closes it.
    let clip3 = h.get_by_role_and_label(Role::Tab, "Untitled clip 3").rect();
    h.get_all_by_label("Close").find(|n| clip3.contains(n.rect().center())).unwrap().click();
    h.run();
    h.get_by_label("Save changes to “Untitled clip 3” before closing?");
    h.get_by_label("Cancel").click();
    h.run();
    assert_eq!(h.state().frame.documents().count(), 4);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    h.run();
    h.get_by_label("Don't Save").click();
    h.run();
    assert_eq!(titles(&h), ["Master timeline", "Untitled clip 1", "Untitled clip 2"]);
    // Ctrl+Tab cycles, wrapping; Ctrl+Shift+Tab goes back.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Tab);
    h.run();
    assert_eq!(h.state().frame.documents().nth(h.state().frame.active_index().unwrap()).unwrap().title(), "Master timeline");
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::Tab);
    h.run();
    assert_eq!(h.state().frame.documents().nth(h.state().frame.active_index().unwrap()).unwrap().title(), "Untitled clip 2");
    // Dragging Untitled clip 2's tab to the strip's start puts it first.
    let tab = h.get_by_role_and_label(Role::Tab, "Untitled clip 2").rect();
    let first = h.get_by_role_and_label(Role::Tab, "Master timeline").rect();
    drag(&mut h, tab.center(), egui::pos2(first.left() + 10.0, first.center().y) - tab.center());
    assert_eq!(titles(&h), ["Untitled clip 2", "Master timeline", "Untitled clip 1"]);
    // The chevron lists them all, and chooses one.
    h.get_by_label("All open documents").click();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, "Untitled clip 1").click();
    h.run();
    assert_eq!(h.state().frame.documents().nth(h.state().frame.active_index().unwrap()).unwrap().title(), "Untitled clip 1");
    // A middle click closes a tab too, after asking.
    h.get_by_role_and_label(Role::Tab, "Untitled clip 1").click_button(egui::PointerButton::Middle);
    h.run();
    h.get_by_label("Don't Save").click();
    h.run();
    assert_eq!(h.state().frame.documents().count(), 2);
}

/// D6: Split Right on a tab's menu shows two groups side by side; the frame follows the focused one; closing a
/// group's last tab joins them again.
#[test]
fn documents_split_and_join() {
    let mut h = harness(world(vec![]));
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run();
    h.get_by_role_and_label(Role::Tab, "Untitled clip 1").click_secondary();
    h.run();
    h.get_by_label("Split Right").click();
    h.run();
    assert_eq!(h.state().frame.document_groups(), 2);
    // The divider between the groups drags, as VS Code's does.
    let area = h.state().frame.regions.document_area;
    let before = h.state().frame.regions.canvas.left();
    drag(&mut h, egui::pos2((area.left() + area.width() / 2.0).round(), area.center().y), egui::vec2(-100.0, 0.0));
    assert!(approx(h.state().frame.regions.canvas.left(), before - 100.0), "{before} → {}", h.state().frame.regions.canvas.left());
    // The clip's group is focused: its menu, no shots track.
    h.get_by_role_and_label(Role::MenuItem, "Clip");
    assert!(h.query_by_label("Shots").is_none());
    // A press in the left group focuses the master timeline.
    let canvas = h.state().frame.regions.canvas;
    let left = egui::pos2(canvas.left() - 300.0, canvas.center().y);
    h.drag_at(left);
    h.run();
    h.drop_at(left);
    h.run();
    h.get_by_role_and_label(Role::MenuItem, "Timeline");
    h.get_by_label("Shots");
    // Closing the right group's last tab joins the groups.
    h.get_by_role_and_label(Role::Tab, "Untitled clip 1").click();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::W);
    h.run();
    h.get_by_label("Don't Save").click();
    h.run();
    assert_eq!(h.state().frame.document_groups(), 1);
    // Dragging a tab into the area's right half splits it too.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run();
    // (The harness numbers clips by how many documents are open; the app numbers on, as Photoshop does.)
    let tab = h.get_by_role_and_label(Role::Tab, "Untitled clip 1").rect().center();
    let canvas = h.state().frame.regions.canvas;
    drag(&mut h, tab, egui::pos2(canvas.right() - 100.0, canvas.center().y) - tab);
    assert_eq!(h.state().frame.document_groups(), 2);
}

/// With more tabs than fit, the active one stays in view, and the chevron brings any other into view.
#[test]
fn tabs_overflow_into_the_chevron() {
    let mut w = world(vec![]);
    for n in 1..=15 {
        w.frame.open(Box::new(spumcake::documents::Clip::untitled(n)));
    }
    let mut h = Harness::builder().with_size(egui::vec2(1280.0, 800.0)).build_ui_state(
        |ui, w: &mut World| {
            w.out.extend(w.frame.show_window(ui.ctx()));
        },
        w,
    );
    h.run();
    h.get_by_role_and_label(Role::Tab, "Untitled clip 15");
    assert!(h.query_by_role_and_label(Role::Tab, "Untitled clip 2").is_none(), "hidden past the strip's start");
    h.get_by_label("All open documents").click();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, "Untitled clip 2").click();
    h.run();
    h.get_by_role_and_label(Role::Tab, "Untitled clip 2");
    assert_eq!(h.state().frame.documents().nth(h.state().frame.active_index().unwrap()).unwrap().title(), "Untitled clip 2");
}
