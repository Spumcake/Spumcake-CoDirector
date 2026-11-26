//! The document area: one tab group, or two side by side when split, each its tabs, a chevron that lists all
//! its documents, and its active document's canvas. Tabs close with their × or a middle click, reorder by
//! dragging, and split to the right; the frame follows the focused group's active document.

use super::{Fit, Frame, HAND, LATER, Open, View, canvas, tokens::size, widgets};
use crate::egui;
use egui::{Rect, pos2, vec2};

/// A group of document tabs: the documents' places in the frame's list, in tab order, and the active one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct DocGroup {
    pub docs: Vec<usize>,
    pub active: usize,
}

/// A document tab being dragged: to reorder it, or to split it to the right.
#[derive(Clone, Copy, Debug)]
pub(super) struct TabDrag {
    pub doc: usize,
    pub group: usize,
}

const CHEVRON: f32 = 28.0;

impl Frame {
    /// Keeps `active` as the focused group's active document.
    pub(super) fn sync_active(&mut self) {
        self.doc_groups.retain(|g| !g.docs.is_empty());
        for g in &mut self.doc_groups {
            g.active = g.active.min(g.docs.len() - 1);
        }
        if self.doc_groups.is_empty() {
            self.focused_group = 0;
            self.active = None;
            return;
        }
        self.focused_group = self.focused_group.min(self.doc_groups.len() - 1);
        let g = &mut self.doc_groups[self.focused_group];
        g.active = g.active.min(g.docs.len() - 1);
        self.active = Some(g.docs[g.active]);
    }

    /// Opens a document in a new tab of the focused group and makes it active.
    pub fn open(&mut self, document: Box<dyn super::Document>) {
        let tool = document.tools().iter().find(|t| t.available).map(|t| t.id).unwrap_or(HAND.id);
        self.documents.push(Open { document, tool, view: View { zoom: 1.0, pan: egui::Vec2::ZERO, fit: Some(Fit::Screen) } });
        let index = self.documents.len() - 1;
        if self.doc_groups.is_empty() {
            self.doc_groups.push(DocGroup::default());
            self.focused_group = 0;
        }
        let g = &mut self.doc_groups[self.focused_group];
        g.docs.push(index);
        g.active = g.docs.len() - 1;
        self.sync_active();
    }

    /// Makes a document active in its group, and its group the focused one.
    pub fn activate(&mut self, index: usize) {
        for (n, g) in self.doc_groups.iter_mut().enumerate() {
            if let Some(k) = g.docs.iter().position(|&d| d == index) {
                g.active = k;
                self.focused_group = n;
            }
        }
        self.sync_active();
    }

    /// How many tab groups the document area shows.
    pub fn document_groups(&self) -> usize {
        self.doc_groups.len()
    }

    /// The documents of a group, in tab order, by their place in `documents()`.
    pub fn group_documents(&self, group: usize) -> Vec<usize> {
        self.doc_groups.get(group).map(|g| g.docs.clone()).unwrap_or_default()
    }

    /// Closes a document, asking first when it is unsaved, unless `asked` says the user already answered.
    pub fn close_document(&mut self, index: usize, asked: bool) {
        let Some(open) = self.documents.get(index) else { return };
        if !open.document.closable() {
            return;
        }
        if open.document.dirty() && !asked {
            self.confirm_close = Some(index);
            return;
        }
        self.documents.remove(index);
        for g in &mut self.doc_groups {
            if let Some(k) = g.docs.iter().position(|&d| d == index) {
                g.docs.remove(k);
                if g.active > k || g.active >= g.docs.len() {
                    g.active = g.active.saturating_sub(1);
                }
            }
            for d in &mut g.docs {
                if *d > index {
                    *d -= 1;
                }
            }
        }
        // A group's last tab gone, the groups join again.
        self.sync_active();
    }

    /// The next or previous tab of the focused group, wrapping, as Ctrl+Tab and Ctrl+Shift+Tab.
    pub(super) fn cycle(&mut self, step: isize) {
        let Some(g) = self.doc_groups.get_mut(self.focused_group) else { return };
        let n = g.docs.len() as isize;
        g.active = ((g.active as isize + step).rem_euclid(n)) as usize;
        self.sync_active();
    }

    /// Moves a document into a group to the right of its own, making the area two groups.
    pub fn split_right(&mut self, index: usize) {
        if self.doc_groups.len() >= 2 {
            self.move_to_group(index, 1);
            return;
        }
        let Some(g) = self.doc_groups.first_mut() else { return };
        if g.docs.len() < 2 {
            return;
        }
        g.docs.retain(|&d| d != index);
        self.doc_groups.push(DocGroup { docs: vec![index], active: 0 });
        self.focused_group = 1;
        self.sync_active();
    }

    /// Moves a document to the other group, as its last tab, and focuses it there.
    pub(super) fn move_to_group(&mut self, index: usize, to: usize) {
        if to >= self.doc_groups.len() {
            return;
        }
        for g in &mut self.doc_groups {
            g.docs.retain(|&d| d != index);
        }
        let g = &mut self.doc_groups[to];
        g.docs.push(index);
        g.active = g.docs.len() - 1;
        self.focused_group = to;
        // An emptied group joins the other; the focused one is found again by its document.
        self.doc_groups.retain(|g| !g.docs.is_empty());
        self.activate(index);
    }

    pub(super) fn documents_area(&mut self, ui: &mut egui::Ui) {
        let p = self.theme.palette();
        let full = ui.available_rect_before_wrap();
        if self.doc_groups.is_empty() {
            ui.painter().rect_filled(full, 0.0, p.well);
            self.pointer = None;
            return;
        }
        // A press anywhere in a group focuses it, before anything in it acts.
        let count = self.doc_groups.len();
        self.regions.document_area = full;
        let rects: Vec<Rect> = if count >= 2 {
            let x = (full.left() + full.width() * self.split).round();
            self.grips.push((super::docks::Grip::Split, Rect::from_x_y_ranges(x - 2.0..=x + 2.0, full.y_range())));
            vec![Rect::from_x_y_ranges(full.left()..=x, full.y_range()), Rect::from_x_y_ranges(x..=full.right(), full.y_range())]
        } else {
            vec![full]
        };
        let on_divider = |at: egui::Pos2| count >= 2 && (at.x - rects[0].right()).abs() <= 3.0;
        if let Some(at) = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()))
            && !on_divider(at)
            && let Some(n) = rects.iter().position(|r| r.contains(at))
            && n != self.focused_group
        {
            self.focused_group = n;
            self.sync_active();
        }
        self.pointer = None;
        for (n, rect) in rects.iter().enumerate() {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(*rect).layout(egui::Layout::top_down(egui::Align::Min)));
            child.set_clip_rect(*rect);
            self.group(&mut child, n);
            if n + 1 < count {
                ui.painter().vline(rect.right(), rect.y_range(), egui::Stroke::new(1.0, p.divider));
            }
        }
        self.tab_drop(ui, full, &rects);
        ui.allocate_rect(full, egui::Sense::hover());
    }

    fn group(&mut self, ui: &mut egui::Ui, n: usize) {
        let p = self.theme.palette();
        let focused = n == self.focused_group;
        let full = ui.max_rect();
        let strip = Rect::from_min_size(full.min, vec2(full.width(), size::DOCUMENT_TABS));
        ui.painter().rect_filled(strip, 0.0, p.bar);
        ui.painter().hline(strip.x_range(), strip.bottom() - 0.5, egui::Stroke::new(1.0, p.divider));
        let group = self.doc_groups[n].clone();
        // The tabs that fit before the chevron, starting late enough that the active one shows.
        let widths: Vec<f32> = group.docs.iter().map(|&d| widgets::document_tab_width(ui, &self.documents[d].document.title())).collect();
        let room = strip.width() - CHEVRON;
        let mut first = 0;
        while first < group.active && widths[first..=group.active].iter().sum::<f32>() > room {
            first += 1;
        }
        let mut x = strip.left();
        let mut chosen = None;
        let mut close: Vec<usize> = Vec::new();
        let mut menu_split = None;
        for (k, &d) in group.docs.iter().enumerate().skip(first) {
            if x + widths[k] > strip.left() + room && k != first {
                break;
            }
            let doc = &self.documents[d].document;
            let look = widgets::TabLook { icon: doc.icon(), title: doc.title(), dirty: doc.dirty(), active: k == group.active, focused, closable: doc.closable() };
            let (tab, cross) = widgets::document_tab(ui, pos2(x, strip.top()), &look, ui.id().with(("document tab", d)), &p);
            x = tab.rect.right();
            if tab.clicked() {
                chosen = Some(d);
            }
            if tab.middle_clicked() || cross.is_some_and(|c| c.clicked()) {
                close.push(d);
            }
            if tab.drag_started() {
                self.tab_drag = Some(TabDrag { doc: d, group: n });
            }
            tab.context_menu(|ui| {
                let shortcut = self.registry.shortcut("file.close_document").map(|s| s.label()).unwrap_or_default();
                if widgets::menu_item(ui, "Close", widgets::Lead::Nothing, &shortcut, look.closable, &p).clicked() {
                    close.push(d);
                }
                let others: Vec<usize> = group.docs.iter().copied().filter(|&o| o != d && self.documents[o].document.closable()).collect();
                if widgets::menu_item(ui, "Close Others", widgets::Lead::Nothing, "", !others.is_empty(), &p).clicked() {
                    close.extend(others);
                }
                ui.separator();
                let can_split = self.doc_groups.len() >= 2 || group.docs.len() >= 2;
                let label = if self.doc_groups.len() >= 2 { if n == 0 { "Move to Right Group" } else { "Move to Left Group" } } else { "Split Right" };
                if widgets::menu_item(ui, label, widgets::Lead::Nothing, "", can_split, &p).clicked() {
                    menu_split = Some(d);
                }
            });
        }
        // The chevron, listing every document of the group.
        let chevron = Rect::from_min_size(pos2(strip.right() - CHEVRON, strip.top()), vec2(CHEVRON, size::DOCUMENT_TABS - 1.0));
        let mut end = ui.new_child(egui::UiBuilder::new().max_rect(chevron).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)));
        let all = widgets::icon_button(&mut end, "nav-arrow-down", false, &p);
        widgets::named(&all, egui::WidgetType::Button, true, "All open documents");
        let all = all.on_hover_text("All open documents");
        egui::Popup::menu(&all).align(egui::RectAlign::BOTTOM_END).show(|ui| {
            ui.set_min_width(220.0);
            for (k, &d) in group.docs.iter().enumerate() {
                let doc = &self.documents[d].document;
                if widgets::menu_item(ui, &doc.title(), widgets::Lead::Check(k == group.active), "", true, &p).clicked() {
                    chosen = Some(d);
                }
            }
        });
        if let Some(d) = chosen {
            self.activate(d);
        }
        if let Some(d) = menu_split {
            if self.doc_groups.len() >= 2 { self.move_to_group(d, 1 - n) } else { self.split_right(d) }
        }
        for d in close {
            self.close_later(d);
        }
        // Tabs dragged along the strip reorder as the pointer passes their neighbours' middles.
        if let Some(drag) = self.tab_drag
            && drag.group == n
            && let Some(at) = ui.input(|i| i.pointer.latest_pos())
            && strip.expand2(vec2(0.0, 12.0)).contains(at)
        {
            self.reorder(n, drag.doc, at.x, strip.left(), first, &widths);
        }
        // The canvas, with rulers.
        let rest = Rect::from_min_max(pos2(full.left(), strip.bottom()), full.max);
        let Some(d) = self.doc_groups.get(n).and_then(|g| g.docs.get(g.active)).copied() else { return };
        if focused {
            self.regions.document_tabs = strip;
            self.regions.canvas = rest;
        }
        let tool = self.documents[d].tool;
        let hint = self.tools(d).into_iter().find(|t| t.id == tool).map(|t| t.hint);
        let open = &mut self.documents[d];
        let pan = open.view.pan;
        let mut canvas_ui = ui.new_child(egui::UiBuilder::new().max_rect(rest).id_salt(("canvas", n)));
        let pointer = canvas::show(&mut canvas_ui, rest, open.document.as_mut(), &mut open.view, tool, &p);
        let moved = self.documents[d].view.pan - pan;
        if self.scroll_all && moved != egui::Vec2::ZERO {
            for (o, other) in self.documents.iter_mut().enumerate() {
                if o != d {
                    other.view.pan += moved;
                }
            }
        }
        if pointer.is_some() {
            self.pointer = pointer;
            self.hint = hint.map(str::to_string);
        }
    }

    /// Moves the dragged tab to the place the pointer has reached along the strip.
    fn reorder(&mut self, n: usize, doc: usize, x: f32, left: f32, first: usize, widths: &[f32]) {
        let g = &mut self.doc_groups[n];
        let Some(from) = g.docs.iter().position(|&d| d == doc) else { return };
        let mut edge = left;
        let mut to = from;
        for k in first..g.docs.len() {
            let middle = edge + widths[k] / 2.0;
            if k < from && x < middle {
                to = to.min(k);
            }
            if k > from && x > middle {
                to = k;
            }
            edge += widths[k];
        }
        if to != from {
            let d = g.docs.remove(from);
            g.docs.insert(to, d);
            g.active = to;
            self.sync_active();
        }
    }

    /// A tab dragged off its strip: into the area's right half it splits right, or onto the other group it
    /// moves there; the place is lit while dragging.
    fn tab_drop(&mut self, ui: &egui::Ui, full: Rect, rects: &[Rect]) {
        let Some(drag) = self.tab_drag else { return };
        let p = self.theme.palette();
        let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        let below_tabs = |r: &Rect| Rect::from_min_max(pos2(r.left(), r.top() + size::DOCUMENT_TABS), r.max);
        let target = at.filter(|at| !rects.iter().any(|r| Rect::from_min_size(r.min, vec2(r.width(), size::DOCUMENT_TABS)).contains(*at))).and_then(|at| {
            if rects.len() >= 2 {
                rects.iter().position(|r| below_tabs(r).contains(at)).filter(|&g| g != drag.group).map(|g| (g, below_tabs(&rects[g])))
            } else {
                let right = Rect::from_min_max(pos2(full.center().x, full.top() + size::DOCUMENT_TABS), full.max);
                (right.contains(at) && self.doc_groups[0].docs.len() >= 2).then_some((1, right))
            }
        });
        if let Some((_, lit)) = target {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("tab drop")));
            painter.rect_filled(lit, 0.0, p.accent.gamma_multiply(0.2));
            painter.rect_stroke(lit, 0.0, egui::Stroke::new(2.0, p.accent), egui::StrokeKind::Inside);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.tab_drag = None;
            return;
        }
        if !down {
            if let Some((g, _)) = target {
                if self.doc_groups.len() >= 2 { self.move_to_group(drag.doc, g) } else { self.split_right(drag.doc) }
            }
            self.tab_drag = None;
        }
    }

    /// Closes documents chosen this frame once the frame's borrows are done, asking first for unsaved ones.
    fn close_later(&mut self, d: usize) {
        if !self.pending_close.contains(&d) {
            self.pending_close.push(d);
        }
    }

    /// Runs the closes chosen this frame, from the last place to the first so places stay right.
    pub(super) fn closes(&mut self) {
        let mut pending = std::mem::take(&mut self.pending_close);
        pending.sort_unstable();
        pending.dedup();
        for d in pending.into_iter().rev() {
            self.close_document(d, false);
            if self.confirm_close.is_some() {
                break;
            }
        }
    }

    /// Save, Don't Save or Cancel for an unsaved document, as Photoshop asks.
    pub(super) fn confirm(&mut self, ctx: &egui::Context) {
        let Some(d) = self.confirm_close else { return };
        let Some(open) = self.documents.get(d) else {
            self.confirm_close = None;
            return;
        };
        let p = self.theme.palette();
        let title = open.document.title();
        let mut answer = None;
        egui::Modal::new(egui::Id::new("confirm close")).frame(egui::Frame::window(&ctx.global_style()).fill(p.panel)).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(egui::RichText::new(format!("Save changes to “{title}” before closing?")).color(p.bright));
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Your changes are lost if you don't save them.").color(p.muted));
            ui.add_space(12.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
                if ui.button("Don't Save").clicked() {
                    answer = Some(true);
                }
                // Saving a clip arrives with clips.
                ui.add_enabled(false, egui::Button::new("Save")).on_disabled_hover_text(format!("Saving a clip · {LATER}"));
            });
        });
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            answer = Some(false);
        }
        match answer {
            Some(true) => {
                self.confirm_close = None;
                self.close_document(d, true);
            }
            Some(false) => self.confirm_close = None,
            None => {}
        }
    }
}
