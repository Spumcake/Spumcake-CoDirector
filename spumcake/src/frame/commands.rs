//! The command registry: every command the menubar, the command palette, tooltips and the Keyboard
//! Shortcuts dialog show. Nothing in those names a command; they read this.

use crate::egui;
use std::collections::BTreeMap;

/// A key with its modifiers, as the user presses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: egui::Key,
}

impl Shortcut {
    pub const fn key(key: egui::Key) -> Self {
        Self { ctrl: false, shift: false, alt: false, key }
    }
    pub const fn ctrl(key: egui::Key) -> Self {
        Self { ctrl: true, shift: false, alt: false, key }
    }
    pub const fn ctrl_shift(key: egui::Key) -> Self {
        Self { ctrl: true, shift: true, alt: false, key }
    }
    pub const fn ctrl_alt_shift(key: egui::Key) -> Self {
        Self { ctrl: true, shift: true, alt: true, key }
    }

    /// As menus print it: "Ctrl+Shift+P".
    pub fn label(&self) -> String {
        let mut text = String::new();
        if self.ctrl {
            text.push_str("Ctrl+");
        }
        if self.alt {
            text.push_str("Alt+");
        }
        if self.shift {
            text.push_str("Shift+");
        }
        // Symbols as Photoshop shows them, such as Ctrl+= and Ctrl+-, but arrows by name, which Inter draws.
        text.push_str(match self.key {
            egui::Key::Tab => "Tab",
            egui::Key::Escape => "Esc",
            egui::Key::Minus => "-",
            egui::Key::ArrowUp | egui::Key::ArrowDown | egui::Key::ArrowLeft | egui::Key::ArrowRight => self.key.name(),
            key => key.symbol_or_name(),
        });
        text
    }

    /// As settings store it: the label.
    pub fn parse(text: &str) -> Option<Self> {
        let mut shortcut = Self::key(egui::Key::A);
        let mut key = None;
        // "Ctrl++" ends in the Plus key, which is also the separator.
        let text = match text.strip_suffix("++") {
            Some(rest) => {
                key = Some(egui::Key::Plus);
                rest
            }
            None => text,
        };
        for part in text.split('+').filter(|p| !p.is_empty()) {
            match part {
                "Ctrl" => shortcut.ctrl = true,
                "Shift" => shortcut.shift = true,
                "Alt" => shortcut.alt = true,
                "," => key = Some(egui::Key::Comma),
                "Esc" => key = Some(egui::Key::Escape),
                name => key = egui::Key::from_name(name),
            }
        }
        shortcut.key = key?;
        Some(shortcut)
    }

    /// Ctrl as egui's logical command key, which it matches to Ctrl on Linux and Windows and to Cmd on a Mac.
    fn modifiers(&self) -> egui::Modifiers {
        egui::Modifiers { alt: self.alt, ctrl: false, shift: self.shift, mac_cmd: false, command: self.ctrl }
    }

    /// How many modifiers it needs: egui matches Ctrl+K while Alt and Shift are held too, so shortcuts
    /// needing more modifiers are tried first.
    pub fn modifier_count(&self) -> usize {
        self.ctrl as usize + self.shift as usize + self.alt as usize
    }

    /// Takes the key press out of this frame's input when it was pressed with these modifiers.
    pub fn consume(&self, input: &mut egui::InputState) -> bool {
        input.consume_shortcut(&egui::KeyboardShortcut::new(self.modifiers(), self.key))
    }
}

/// Where a command belongs: the frame's own menus, or the menus of one kind of document, shown while a
/// document of that kind is active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Frame,
    Kind(&'static str),
}

#[derive(Clone, Debug)]
pub struct Command {
    /// Such as `file.open_folder`.
    pub id: &'static str,
    pub label: &'static str,
    /// The menu it sits in, such as "File".
    pub menu: &'static str,
    /// Commands in a menu are grouped, with a separator between groups, and kept in registration order.
    pub group: u8,
    pub shortcut: Option<Shortcut>,
    pub scope: Scope,
    /// False for a command whose feature arrives in a later version: shown, disabled, with a tooltip.
    pub available: bool,
    /// A second shortcut that always runs it and that the user does not change, such as Ctrl+Shift+P.
    pub also: Option<Shortcut>,
    /// A submenu of its menu it sits in, such as "Theme" in View.
    pub submenu: Option<&'static str>,
    /// An Iconoir icon, which a rail popup shows beside it.
    pub icon: Option<&'static str>,
}

impl Command {
    pub const fn new(id: &'static str, label: &'static str, menu: &'static str, group: u8) -> Self {
        Self { id, label, menu, group, shortcut: None, scope: Scope::Frame, available: true, also: None, submenu: None, icon: None }
    }
    pub const fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }
    pub const fn kind(mut self, kind: &'static str) -> Self {
        self.scope = Scope::Kind(kind);
        self
    }
    pub const fn also(mut self, shortcut: Shortcut) -> Self {
        self.also = Some(shortcut);
        self
    }
    pub const fn submenu(mut self, submenu: &'static str) -> Self {
        self.submenu = Some(submenu);
        self
    }
    pub const fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }
    pub const fn later(mut self) -> Self {
        self.available = false;
        self
    }
}

/// What the user reads on a command whose feature comes later.
pub const LATER: &str = "Arrives in a later version";

/// The frame's menus, in order. A document kind's own menus sit between View and Window.
pub const FRAME_MENUS_BEFORE: [&str; 3] = ["File", "Edit", "View"];
pub const FRAME_MENUS_AFTER: [&str; 3] = ["Window", "Assistant", "Help"];

#[derive(Default)]
pub struct Registry {
    commands: Vec<Command>,
    /// The menus each document kind adds, in order.
    kind_menus: BTreeMap<&'static str, Vec<&'static str>>,
    /// Shortcuts the user changed, by command id; `None` removes a command's shortcut.
    overrides: BTreeMap<String, Option<Shortcut>>,
}

impl Registry {
    pub fn add(&mut self, command: Command) {
        assert!(self.get(command.id).is_none(), "command `{}` registered twice", command.id);
        if let Scope::Kind(kind) = command.scope {
            let menus = self.kind_menus.entry(kind).or_default();
            if !menus.contains(&command.menu) {
                menus.push(command.menu);
            }
        }
        self.commands.push(command);
    }

    pub fn get(&self, id: &str) -> Option<&Command> {
        self.commands.iter().find(|c| c.id == id)
    }

    pub fn all(&self) -> &[Command] {
        &self.commands
    }

    /// The menubar's menus while a document of `kind` is active.
    pub fn menus(&self, kind: Option<&str>) -> Vec<&'static str> {
        let mut menus: Vec<&'static str> = FRAME_MENUS_BEFORE.to_vec();
        if let Some(kind) = kind
            && let Some(own) = self.kind_menus.get(kind)
        {
            menus.extend(own);
        }
        menus.extend(FRAME_MENUS_AFTER);
        menus
    }

    /// The commands of one menu, in its groups, for the active document's kind.
    pub fn menu(&self, menu: &str, kind: Option<&str>) -> Vec<&Command> {
        self.commands.iter().filter(|c| c.menu == menu && self.in_scope(c, kind)).collect()
    }

    pub fn in_scope(&self, command: &Command, kind: Option<&str>) -> bool {
        match command.scope {
            Scope::Frame => true,
            Scope::Kind(k) => Some(k) == kind,
        }
    }

    /// A command's shortcut, with the user's change applied.
    pub fn shortcut(&self, id: &str) -> Option<Shortcut> {
        match self.overrides.get(id) {
            Some(changed) => *changed,
            None => self.get(id).and_then(|c| c.shortcut),
        }
    }

    pub fn set_shortcut(&mut self, id: &str, shortcut: Option<Shortcut>) {
        let default = self.get(id).and_then(|c| c.shortcut);
        if shortcut == default {
            self.overrides.remove(id);
        } else {
            self.overrides.insert(id.to_string(), shortcut);
        }
    }

    /// Another command that already uses `shortcut`, in a scope that can be active with `id`'s.
    pub fn clash(&self, id: &str, shortcut: Shortcut) -> Option<&Command> {
        let scope = self.get(id)?.scope;
        self.commands.iter().find(|c| {
            c.id != id
                && self.shortcut(c.id) == Some(shortcut)
                && (c.scope == Scope::Frame || scope == Scope::Frame || c.scope == scope)
        })
    }

    pub fn overrides(&self) -> &BTreeMap<String, Option<Shortcut>> {
        &self.overrides
    }

    pub fn set_overrides(&mut self, overrides: BTreeMap<String, Option<Shortcut>>) {
        self.overrides = overrides;
    }
}
