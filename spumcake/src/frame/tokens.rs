//! The design tokens: one set of sizes at 100 %, the Dark and Light themes, and the one UI scale, from the
//! design philosophy in desktop-design.md sections 4 and 5. Nothing in the frame has a size or colour of its
//! own; the UI scale multiplies every size through egui's zoom factor.

use crate::egui;
use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Sizes in points at 100 %.
pub mod size {
    pub const MENUBAR: f32 = 24.0;
    pub const OPTIONS_BAR: f32 = 32.0;
    pub const DOCUMENT_TABS: f32 = 26.0;
    pub const RULER: f32 = 16.0;
    pub const PANEL_TABS: f32 = 24.0;
    pub const ROW: f32 = 22.0;
    pub const PROPERTY_ROW: f32 = 24.0;
    pub const STATUS_BAR: f32 = 22.0;
    pub const RAIL: f32 = 36.0;
    pub const TOOL_COLUMN: f32 = 36.0;
    pub const TOOL_BUTTON: f32 = 28.0;
    pub const ICON_BUTTON: f32 = 24.0;
    pub const ICON: f32 = 16.0;
    pub const TOOL_ICON: f32 = 18.0;
    pub const TEXT: f32 = 12.0;
    pub const SMALL_TEXT: f32 = 11.0;
    pub const CONTROL: f32 = 22.0;
    pub const FIELD: f32 = 20.0;
    pub const RADIUS_CONTROL: u8 = 3;
    pub const RADIUS_MENU: u8 = 4;
    pub const SIDE_PANEL: f32 = 240.0;
    pub const SIDE_PANEL_MIN: f32 = 170.0;
    pub const DOCK_MIN: f32 = 220.0;
    pub const TIMELINE_HEADER: f32 = 28.0;
    pub const TIMELINE_RULER: f32 = 20.0;
    pub const TRACK: f32 = 24.0;
    pub const TRACK_TALL: f32 = 40.0;
    pub const TRACK_HEADERS: f32 = 160.0;
    pub const MENU_MIN_WIDTH: f32 = 240.0;
}

/// The UI scales the user chooses from.
pub const SCALES: [f32; 4] = [0.9, 1.0, 1.25, 1.5];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// A theme's colours. The work is the brightest thing on screen; one accent marks selection and focus.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub surround: Color32,
    pub well: Color32,
    pub panel: Color32,
    pub bar: Color32,
    pub bar2: Color32,
    pub divider: Color32,
    pub line: Color32,
    pub text: Color32,
    pub bright: Color32,
    pub muted: Color32,
    pub dim: Color32,
    pub field: Color32,
    pub hover: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub section: Color32,
    pub menu: Color32,
    pub status: Color32,
    pub artboard: Color32,
    pub track: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

impl Theme {
    /// What the user reads for it.
    pub fn name(&self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Light => "Light",
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            Theme::Dark => Palette {
                surround: hex(0x1E1E1E),
                well: hex(0x282828),
                panel: hex(0x2E2E2E),
                bar: hex(0x262626),
                bar2: hex(0x2A2A2A),
                divider: hex(0x191919),
                line: hex(0x3A3A3A),
                text: hex(0xD6D6D6),
                bright: hex(0xF2F2F2),
                muted: hex(0x9A9A9A),
                dim: hex(0x6E6E6E),
                field: hex(0x222222),
                hover: Color32::from_rgba_unmultiplied(255, 255, 255, 15),
                accent: hex(0x3B82F6),
                accent_dim: Color32::from_rgba_unmultiplied(59, 130, 246, 71),
                section: hex(0x2B2B2B),
                menu: hex(0x2F2F2F),
                status: hex(0x1A1A1A),
                artboard: hex(0x101010),
                track: hex(0x262626),
            },
            Theme::Light => Palette {
                surround: hex(0xD4D4D4),
                well: hex(0xC8C8C8),
                panel: hex(0xEDEDED),
                bar: hex(0xE2E2E2),
                bar2: hex(0xE6E6E6),
                divider: hex(0xBDBDBD),
                line: hex(0xC4C4C4),
                text: hex(0x262626),
                bright: hex(0x0E0E0E),
                muted: hex(0x5E5E5E),
                dim: hex(0x8A8A8A),
                field: hex(0xFFFFFF),
                hover: Color32::from_rgba_unmultiplied(0, 0, 0, 15),
                accent: hex(0x2F6FE0),
                accent_dim: Color32::from_rgba_unmultiplied(47, 111, 224, 56),
                section: hex(0xE4E4E4),
                menu: hex(0xF4F4F4),
                status: hex(0xDCDCDC),
                artboard: hex(0xFFFFFF),
                track: hex(0xE3E3E3),
            },
        }
    }
}

/// Inter, the UI's face, carried over from 0.1 with its licence.
const INTER: &[u8] = include_bytes!("../../assets/fonts/Inter-Variable.ttf");

/// Installs Inter as the UI's face and Iconoir's glyph fonts, once per context.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("Inter".into(), Arc::new(egui::FontData::from_static(INTER)));
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "Inter".into());
    for font in iconflow::fonts() {
        fonts.font_data.insert(font.family.to_string(), Arc::new(egui::FontData::from_static(font.bytes)));
        fonts.families.entry(FontFamily::Name(font.family.into())).or_default().insert(0, font.family.to_string());
    }
    ctx.set_fonts(fonts);
}

/// An Iconoir icon as a glyph and the font to draw it in. Panics on a name Iconoir does not have, which a
/// test catches for every icon the app names.
pub fn icon(name: &str, points: f32) -> (String, FontId) {
    let icon = iconflow::try_icon(iconflow::Pack::Iconoir, name, iconflow::Style::Regular, iconflow::Size::Regular)
        .unwrap_or_else(|error| panic!("Iconoir has no `{name}`: {error}"));
    let glyph = char::from_u32(icon.codepoint).unwrap_or('?');
    (glyph.to_string(), FontId::new(points, FontFamily::Name(icon.family.into())))
}

/// Applies a theme and a UI scale to the whole context.
pub fn apply(ctx: &egui::Context, theme: Theme, scale: f32) {
    let p = theme.palette();
    ctx.set_theme(match theme {
        Theme::Dark => egui::Theme::Dark,
        Theme::Light => egui::Theme::Light,
    });
    ctx.all_styles_mut(|style| {
        use size::*;
        style.text_styles = [
            (TextStyle::Body, FontId::proportional(TEXT)),
            (TextStyle::Button, FontId::proportional(TEXT)),
            (TextStyle::Small, FontId::proportional(SMALL_TEXT)),
            (TextStyle::Heading, FontId::proportional(TEXT)),
            (TextStyle::Monospace, FontId::monospace(TEXT)),
        ]
        .into();
        let s = &mut style.spacing;
        s.item_spacing = egui::vec2(4.0, 4.0);
        s.button_padding = egui::vec2(8.0, 2.0);
        s.interact_size = egui::vec2(20.0, FIELD);
        s.menu_margin = egui::Margin::same(4);
        s.window_margin = egui::Margin::same(12);
        s.indent = 12.0;
        s.icon_width = 14.0;
        s.icon_width_inner = 8.0;
        s.icon_spacing = 4.0;
        let v = &mut style.visuals;
        v.dark_mode = theme == Theme::Dark;
        v.override_text_color = None;
        v.panel_fill = p.panel;
        v.window_fill = p.menu;
        v.window_stroke = Stroke::new(1.0, p.divider);
        v.window_corner_radius = CornerRadius::same(6);
        v.menu_corner_radius = CornerRadius::same(RADIUS_MENU);
        v.window_shadow = egui::Shadow { offset: [0, 2], blur: 8, spread: 0, color: Color32::from_black_alpha(110) };
        v.popup_shadow = v.window_shadow;
        v.extreme_bg_color = p.field;
        v.text_edit_bg_color = Some(p.field);
        v.faint_bg_color = p.section;
        v.selection.bg_fill = p.accent;
        v.selection.stroke = Stroke::new(1.0, p.bright);
        v.hyperlink_color = p.accent;
        v.striped = false;
        v.button_frame = true;
        let r = CornerRadius::same(RADIUS_CONTROL);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = p.panel;
        w.noninteractive.weak_bg_fill = p.panel;
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.divider);
        w.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
        w.noninteractive.corner_radius = r;
        for (state, fill, text) in [
            (&mut w.inactive, p.bar2, p.text),
            (&mut w.hovered, p.line, p.bright),
            (&mut w.active, p.accent, p.bright),
            (&mut w.open, p.line, p.bright),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, p.line);
            state.fg_stroke = Stroke::new(1.0, text);
            state.corner_radius = r;
            state.expansion = 0.0;
        }
        style.animation_time = 0.08;
    });
    ctx.set_zoom_factor(scale);
}
