//! Scenes and the start screen, S1 to S7, driven headless through the studio, with the file dialogs answered
//! here. Settings live in a folder named by an environment variable the whole process shares, so these tests
//! take turns, each with a folder of its own.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use spumcake::egui;
use spumcake::egui::accesskit::Role;
use spumcake::frame::Dock;
use spumcake::studio::{Dialog, Studio};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static TURN: Mutex<()> = Mutex::new(());

/// A test's own folder for settings and test folders, emptied first.
fn place(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("spumcake-scenes-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("settings")).unwrap();
    unsafe { std::env::set_var("SPUMCAKE_SETTINGS_DIR", root.join("settings")) };
    root
}

fn folder(root: &Path, name: &str) -> PathBuf {
    let f = root.join(name);
    std::fs::create_dir_all(f.join("library")).unwrap();
    std::fs::write(f.join("brief.md"), b"").unwrap();
    f
}

fn harness(studio: Studio) -> Harness<'static, Studio> {
    Harness::builder().with_size(egui::vec2(1920.0, 1080.0)).build_ui_state(
        |ui, s: &mut Studio| {
            s.show(ui.ctx());
        },
        studio,
    )
}

fn title(h: &Harness<'static, Studio>) -> String {
    let s = h.state();
    let doc = s.frame.active_index().and_then(|i| s.frame.documents().nth(i)).map(|d| d.title());
    match doc {
        Some(d) => format!("{} — {d}", s.scene.borrow().name()),
        None => "Spumcake for Desktop".into(),
    }
}

/// S1: with no scene open, the start screen: Open Folder…, Open Scene…, the recent lists, and the composer that
/// waits for the assistant; the menubar and status bar as always.
#[test]
fn the_start_screen() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let _root = place("start");
    let mut h = harness(Studio::new(vec![]));
    h.run();
    assert!(h.state().frame.show_home);
    h.get_by_role_and_label(Role::MenuItem, "File");
    h.get_by_label("No jobs running");
    h.get_by_label("Recent scenes");
    h.get_by_label("Recent folders");
    h.get_by_label("What are we making?");
    assert!(h.get_by_label("Describe a scene or a shot").accesskit_node().is_disabled());
    // The rail's views wait for a scene, saying so.
    assert!(h.get_by_role_and_label(Role::Button, "Explorer").accesskit_node().is_disabled());
    h.get_by_label_contains("Open Folder…").click();
    h.run();
    assert_eq!(h.state().dialog, Some(Dialog::OpenFolder));
    // Saving needs a scene.
    h.get_by_role_and_label(Role::MenuItem, "File").click();
    h.run();
    assert!(h.get_by_label("Save Scene Ctrl+S").accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run();
    // So do the side panel, the canvas's zoom, the documents and the docks, each saying why.
    for (menu, item) in [("View", "Side Panel Ctrl+B"), ("View", "Zoom In Ctrl+="), ("Window", "Reset Layout"), ("Window", "Hide Panels Tab"), ("Window", "Next Document Ctrl+Tab")] {
        h.get_by_role_and_label(Role::MenuItem, menu).click();
        h.run();
        assert!(h.get_by_label(item).accesskit_node().is_disabled(), "{menu} › {item}");
        h.key_press(egui::Key::Escape);
        h.run();
    }
    h.get_by_role_and_label(Role::MenuItem, "Window").click();
    h.run();
    assert!(h.get_by_role_and_label(Role::CheckBox, "Info").accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run();
    // The status bar: Ready, and the version.
    h.get_by_label("Ready");
    h.get_by_label("0.2");
}

/// S2: a folder, from the dialog or the command line, opens an untitled scene: the master timeline with its dot,
/// the Explorer on the folder, the default layout, and the title.
#[test]
fn a_folder_opens_an_untitled_scene() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = place("open");
    let diner = folder(&root, "diner");
    let mut h = harness(Studio::new(vec![]));
    h.run();
    h.state_mut().dialog = None;
    h.state_mut().answer(Dialog::OpenFolder, Some(diner.clone()));
    h.run();
    assert!(!h.state().frame.show_home);
    assert_eq!(title(&h), "Untitled scene — Master timeline");
    h.get_by_label("DINER");
    h.get_by_label("brief.md");
    assert!(h.state().frame.documents().next().unwrap().dirty(), "an untitled scene's tab shows its dot");
    assert_eq!(h.state().frame.layout.panels_in(Dock::Left), ["assistant"]);
    assert!(!h.state().scene.borrow().dirty, "an untitled scene starts unchanged");
    // The command line does the same, once the first has closed cleanly.
    h.state_mut().shutdown();
    let h2 = harness(Studio::new(vec![diner.clone()]));
    assert_eq!(h2.state().scene.borrow().folders, vec![diner]);
}

/// S3: Add Folder to Scene, Remove Folder from Scene and Set Library Folder each mark the scene unsaved; a
/// folder that has gone shows as missing, and the scene still opens.
#[test]
fn folders_and_the_library() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = place("folders");
    let (diner, harbor) = (folder(&root, "diner"), folder(&root, "harbor"));
    let mut h = harness(Studio::new(vec![diner.clone()]));
    h.run();
    h.get_by_label("Add Folder to Scene…").click();
    h.run();
    assert_eq!(h.state().dialog, Some(Dialog::AddFolder));
    h.state_mut().dialog = None;
    h.state_mut().answer(Dialog::AddFolder, Some(harbor.clone()));
    h.run();
    h.get_by_label("HARBOR");
    assert!(h.state().scene.borrow().dirty);
    h.state_mut().answer(Dialog::SetLibrary, Some(diner.join("library")));
    h.run();
    assert_eq!(h.state().scene.borrow().library, Some(diner.join("library")));
    h.get_by_label("HARBOR").click_secondary();
    h.run();
    h.get_by_label("Remove Folder from Scene").click();
    h.run();
    assert_eq!(h.state().scene.borrow().folders, vec![diner.clone()]);
    // Saved, then the harbor folder added and removed from the disk: it shows as missing.
    h.state_mut().answer(Dialog::AddFolder, Some(harbor.clone()));
    let file = root.join("diner.spumcake-scene");
    h.state_mut().save_to(&file).unwrap();
    std::fs::remove_dir_all(&harbor).unwrap();
    let mut h = harness(Studio::new(vec![]));
    h.run();
    h.state_mut().open_scene_file(&file);
    h.run();
    h.get_by_label("HARBOR · missing");
    h.get_by_label("DINER");
}

/// S4: Save Scene As… writes `<name>.spumcake-scene` as JSON where the user chose; the title, the tab and the
/// recent list take its name. The file is read here with no app code.
#[test]
fn a_scene_saves_as_json() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = place("save");
    let diner = folder(&root, "diner");
    let mut h = harness(Studio::new(vec![diner.clone()]));
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND | egui::Modifiers::SHIFT, egui::Key::S);
    h.run();
    let Some(Dialog::SaveSceneAs { offered }) = h.state_mut().dialog.take() else { panic!("Save Scene As asks where") };
    assert_eq!(offered.file_name().unwrap(), "diner.spumcake-scene", "named for its first folder, in it");
    h.state_mut().answer(Dialog::SaveSceneAs { offered }, Some(diner.join("Last order")));
    h.run();
    let file = diner.join("Last order.spumcake-scene");
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(json["format"], 1);
    assert_eq!(json["folders"], serde_json::json!(["."]));
    assert_eq!(json["documents"]["groups"][0]["documents"][0], "master timeline");
    assert!(json["layout"]["left"]["groups"].is_array());
    assert_eq!(json["master_timeline"]["tracks"], serde_json::json!([]));
    assert_eq!(title(&h), "Last order — Master timeline");
    assert!(!h.state().frame.documents().next().unwrap().dirty(), "saved, the tab's dot goes");
    assert_eq!(h.state().settings.recent_scenes.first(), Some(&file));
    // Ctrl+S saves again in place, asking nothing.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    h.run();
    assert!(h.state().dialog.is_none());
}

/// S5: reopening brings back the folders, library, documents in order with the active one, the split, and the
/// layout, also after the settings folder is deleted; closing a saved scene writes its layout without asking.
#[test]
fn a_scene_reopens_as_it_was() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = place("reopen");
    let (diner, harbor) = (folder(&root, "diner"), folder(&root, "harbor"));
    let mut h = harness(Studio::new(vec![diner.clone()]));
    h.run();
    h.state_mut().answer(Dialog::AddFolder, Some(harbor.clone()));
    h.state_mut().answer(Dialog::SetLibrary, Some(diner.join("library")));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
    h.run();
    h.get_by_role_and_label(Role::Tab, "Untitled clip 2").click_secondary();
    h.run();
    h.get_by_label("Split Right").click();
    h.run();
    h.state_mut().frame.layout.right.collapsed = true;
    h.state_mut().frame.layout.side.width = 300.0;
    // Info closed from the Window menu stays closed when the scene reopens.
    h.state_mut().frame.run("window.panel.info");
    h.run();
    let file = root.join("both.spumcake-scene");
    h.state_mut().save_to(&file).unwrap();
    let saved_layout = h.state().frame.layout.clone();
    let saved_arrangement = h.state().frame.arrangement();
    drop(h);
    // The settings folder goes; the file alone brings it all back.
    std::fs::remove_dir_all(root.join("settings")).unwrap();
    let mut h = harness(Studio::new(vec![]));
    h.run();
    h.state_mut().open_scene_file(&file);
    h.run();
    let s = h.state();
    assert_eq!(s.scene.borrow().folders, vec![diner.clone(), harbor.clone()]);
    assert_eq!(s.scene.borrow().library, Some(diner.join("library")));
    assert_eq!(s.frame.layout, saved_layout);
    assert_eq!(s.frame.arrangement(), saved_arrangement);
    assert_eq!(s.frame.document_groups(), 2);
    assert!(!s.frame.layout.shows("info"), "a panel the user closed stays closed");
    assert_eq!(title(&h), "both — Untitled clip 2");
    // Its layout changed, then closed: the unsaved clips are asked about, the layout is not; it is written.
    h.state_mut().frame.layout.left.collapsed = true;
    h.state_mut().frame.run("file.close_scene");
    h.run();
    h.get_by_label_contains("Unsaved, and lost if closed: Untitled clip 1, Untitled clip 2");
    h.get_by_label("Don't Save").click();
    h.run();
    assert!(h.state().frame.show_home);
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(json["layout"]["left"]["collapsed"], true);
}

/// S6: closing an unsaved scene asks Save, Don't Save or Cancel; an unchanged untitled scene closes without
/// asking; after the program is killed, the next start offers the untitled scene back.
#[test]
fn nothing_is_lost() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = place("lost");
    let (diner, harbor) = (folder(&root, "diner"), folder(&root, "harbor"));
    // Unchanged: closes without asking.
    let mut h = harness(Studio::new(vec![diner.clone()]));
    h.run();
    h.state_mut().frame.run("file.close_scene");
    h.run();
    assert!(h.state().frame.show_home);
    h.state_mut().shutdown();
    // Changed: asks; Cancel keeps it; Don't Save closes it.
    let mut h = harness(Studio::new(vec![diner.clone()]));
    h.run();
    h.state_mut().answer(Dialog::AddFolder, Some(harbor.clone()));
    h.run();
    h.state_mut().frame.run("file.close_scene");
    h.run();
    h.get_by_label("Save changes to “Untitled scene” before closing?");
    h.get_by_label("Cancel").click();
    h.run();
    assert!(!h.state().frame.show_home);
    h.state_mut().quit();
    h.run();
    h.get_by_label("Don't Save").click();
    h.run();
    assert!(h.state().exit, "quitting, once answered, exits");
    // Killed with a changed untitled scene: the next start offers it back.
    let mut h = harness(Studio::new(vec![diner.clone()]));
    h.run();
    h.state_mut().answer(Dialog::AddFolder, Some(harbor.clone()));
    h.run();
    // The kept scene is written on a thread of its own, within a moment of the change.
    std::thread::sleep(std::time::Duration::from_millis(200));
    drop(h);
    // Started again on a folder, as the command line starts it: the folder waits for the answer, and the
    // kept scene is not written over meanwhile.
    let mut h = harness(Studio::new(vec![diner.clone()]));
    h.run();
    h.run();
    std::thread::sleep(std::time::Duration::from_millis(200));
    h.get_by_label("Spumcake for Desktop closed without saving its untitled scene.");
    h.get_by_label("Restore").click();
    h.run();
    assert_eq!(h.state().scene.borrow().folders, vec![diner.clone(), harbor.clone()]);
    assert!(h.state().scene.borrow().dirty, "restored, it is still unsaved");
    // Killed again; this time Don't Restore, and the folder the command line named opens instead.
    std::thread::sleep(std::time::Duration::from_millis(200));
    drop(h);
    let mut h = harness(Studio::new(vec![harbor.clone()]));
    h.run();
    h.get_by_label("Don't Restore").click();
    h.run();
    assert_eq!(h.state().scene.borrow().folders, vec![harbor]);
    assert!(!h.state().scene.borrow().dirty);
}

/// S7: Ctrl+, opens Settings: Appearance and Keyboard Shortcuts; changes apply at once and persist; a settings
/// file that cannot be read falls back to the defaults and says so in the status bar.
#[test]
fn settings() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let root = place("settings");
    let mut h = harness(Studio::new(vec![]));
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
    h.run();
    let appearance = h.get_by_role_and_label(Role::Tab, "Appearance").rect();
    assert!((appearance.height() - 24.0).abs() < 0.6, "{appearance:?}");
    h.get_by_role_and_label(Role::Tab, "Keyboard Shortcuts").click();
    h.run();
    h.get_by_label("View › Side Panel: Ctrl+B");
    h.get_by_role_and_label(Role::Tab, "Appearance").click();
    h.run();
    // The Theme dropdown, the first of the two.
    h.get_all_by_role(Role::ComboBox).next().unwrap().click();
    h.run();
    h.get_by_label("Light").click();
    h.run();
    assert!(!h.ctx.global_style().visuals.dark_mode, "applied at once");
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("settings/settings.json")).unwrap()).unwrap();
    assert_eq!(json["theme"], "Light");
    // A file that cannot be read: the defaults, said in the status bar.
    std::fs::write(root.join("settings/settings.json"), b"{ not json").unwrap();
    let mut h = harness(Studio::new(vec![]));
    h.run();
    assert!(h.ctx.global_style().visuals.dark_mode);
    h.get_by_label_contains("Settings could not be read");
}
