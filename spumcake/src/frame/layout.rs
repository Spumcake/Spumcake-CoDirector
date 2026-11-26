//! The layout, as systems.md defines it: the side panel, and three docks, each a list of panel groups with
//! their sizes, each group holding panel tabs and an active one, and whether a dock is collapsed to an icon
//! strip. Panels are named by their ids, so the layout can be saved with a scene and read back.

use super::Dock;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub side: SideLayout,
    pub left: DockLayout,
    pub right: DockLayout,
    pub bottom: DockLayout,
    /// Tab hid the docks and the side panel; Tab again brings them back.
    #[serde(default)]
    pub hidden: bool,
    /// Every panel registered when it was saved, so a panel the user closed stays closed, and one added
    /// since goes to its dock.
    #[serde(default)]
    pub known: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SideLayout {
    pub open: bool,
    /// The side view shown, by id.
    pub view: String,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockLayout {
    /// Its width, or the bottom dock's height, in points at 100 %.
    pub size: f32,
    pub collapsed: bool,
    pub groups: Vec<Group>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Group {
    /// Its panels' ids, in tab order.
    pub panels: Vec<String>,
    pub active: usize,
    /// Its height in a side dock, or its width in the bottom dock; the last group takes what is left.
    pub size: f32,
}

/// The sizes of the shell reference's default layout, from desktop-design.md section 4.
pub const SIDE_WIDTH: f32 = 240.0;
pub const LEFT_WIDTH: f32 = 320.0;
pub const RIGHT_WIDTH: f32 = 280.0;
pub const BOTTOM_HEIGHT: f32 = 220.0;
/// A group's least height or width, and a dock's least width or height.
pub const GROUP_MIN: f32 = 80.0;
pub const SIDE_MIN: f32 = 170.0;
pub const SIDE_DOCK_MIN: f32 = 200.0;
pub const BOTTOM_MIN: f32 = 120.0;

impl DockLayout {
    fn empty(size: f32) -> Self {
        Self { size, collapsed: false, groups: Vec::new() }
    }

    pub fn contains(&self, panel: &str) -> bool {
        self.groups.iter().any(|g| g.panels.iter().any(|p| p == panel))
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Takes a panel out, removing its group when it was the group's last.
    fn remove(&mut self, panel: &str) -> bool {
        for g in 0..self.groups.len() {
            if let Some(i) = self.groups[g].panels.iter().position(|p| p == panel) {
                let group = &mut self.groups[g];
                group.panels.remove(i);
                if group.active >= group.panels.len() {
                    group.active = group.panels.len().saturating_sub(1);
                } else if group.active > i {
                    group.active -= 1;
                }
                if group.panels.is_empty() {
                    self.groups.remove(g);
                }
                return true;
            }
        }
        false
    }
}

/// Where a dragged panel tab can land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// Into a group, as its last tab.
    Join(Dock, usize),
    /// As a new group, before the group at this index, or at the end.
    NewGroup(Dock, usize),
}

impl Layout {
    /// The shell reference's layout: each panel in its own group in its own dock, in the order registered,
    /// the side panel on the first view.
    pub fn default_for(panels: &[(String, Dock, Option<f32>)], first_view: &str) -> Self {
        let mut layout = Layout {
            side: SideLayout { open: true, view: first_view.to_string(), width: SIDE_WIDTH },
            left: DockLayout::empty(LEFT_WIDTH),
            right: DockLayout::empty(RIGHT_WIDTH),
            bottom: DockLayout::empty(BOTTOM_HEIGHT),
            hidden: false,
            known: Vec::new(),
        };
        for (id, dock, height) in panels {
            layout.dock_mut(*dock).groups.push(Group { panels: vec![id.clone()], active: 0, size: height.unwrap_or(0.0) });
        }
        layout
    }

    pub fn dock(&self, dock: Dock) -> &DockLayout {
        match dock {
            Dock::Left => &self.left,
            Dock::Right => &self.right,
            Dock::Bottom => &self.bottom,
        }
    }

    pub fn dock_mut(&mut self, dock: Dock) -> &mut DockLayout {
        match dock {
            Dock::Left => &mut self.left,
            Dock::Right => &mut self.right,
            Dock::Bottom => &mut self.bottom,
        }
    }

    /// Where a panel is: its dock and group.
    pub fn find(&self, panel: &str) -> Option<(Dock, usize)> {
        [Dock::Left, Dock::Right, Dock::Bottom].into_iter().find_map(|d| self.dock(d).groups.iter().position(|g| g.panels.iter().any(|p| p == panel)).map(|g| (d, g)))
    }

    pub fn shows(&self, panel: &str) -> bool {
        self.find(panel).is_some()
    }

    /// Takes a panel out of the layout, as closing it does.
    pub fn close(&mut self, panel: &str) {
        for dock in [Dock::Left, Dock::Right, Dock::Bottom] {
            if self.dock_mut(dock).remove(panel) {
                return;
            }
        }
    }

    /// Puts a closed panel back, in its own new group at the end of its dock, and shows it.
    pub fn reopen(&mut self, panel: &str, dock: Dock, height: Option<f32>) {
        if self.shows(panel) {
            return;
        }
        let d = self.dock_mut(dock);
        d.collapsed = false;
        d.groups.push(Group { panels: vec![panel.to_string()], active: 0, size: height.unwrap_or(0.0) });
        self.hidden = false;
    }

    /// Moves a panel to where it was dropped, and makes it its group's active tab.
    pub fn place(&mut self, panel: &str, drop: Drop) {
        let from = self.find(panel);
        // Dropping a group's only panel on its own group, or beside itself, changes nothing.
        if let (Some((d, g)), Drop::Join(dd, gg)) = (from, drop)
            && d == dd
            && g == gg
        {
            return;
        }
        // Indices of the target dock shift when the panel's own group goes away before it.
        let (dock, mut index) = match drop {
            Drop::Join(d, g) | Drop::NewGroup(d, g) => (d, g),
        };
        if let Some((d, g)) = from {
            let was_alone = self.dock(d).groups[g].panels.len() == 1;
            self.close(panel);
            if d == dock && was_alone && g < index {
                index -= 1;
            }
        }
        let target = self.dock_mut(dock);
        target.collapsed = false;
        match drop {
            Drop::Join(..) if index < target.groups.len() => {
                let group = &mut target.groups[index];
                group.panels.push(panel.to_string());
                group.active = group.panels.len() - 1;
            }
            _ => {
                let at = index.min(target.groups.len());
                target.groups.insert(at, Group { panels: vec![panel.to_string()], active: 0, size: 0.0 });
            }
        }
    }

    /// The panels a dock shows, by group, for its icon strip.
    pub fn panels_in(&self, dock: Dock) -> Vec<String> {
        self.dock(dock).groups.iter().flat_map(|g| g.panels.iter().cloned()).collect()
    }

    /// Group sizes along a dock of `length`: groups with a size keep it while every group keeps its least
    /// size; the rest share what is left, and the last takes any remainder.
    pub fn group_sizes(&self, dock: Dock, length: f32) -> Vec<f32> {
        let groups = &self.dock(dock).groups;
        let n = groups.len();
        if n == 0 {
            return Vec::new();
        }
        let fixed: f32 = groups[..n - 1].iter().map(|g| g.size).filter(|s| *s > 0.0).sum();
        let sharing = groups[..n - 1].iter().filter(|g| g.size <= 0.0).count() as f32 + 1.0;
        let share = ((length - fixed) / sharing).max(GROUP_MIN);
        let mut sizes = Vec::with_capacity(n);
        let mut used = 0.0;
        for (k, g) in groups.iter().enumerate() {
            let left = (length - used - GROUP_MIN * (n - 1 - k) as f32).max(GROUP_MIN);
            let size = if k + 1 == n { (length - used).max(0.0) } else { (if g.size > 0.0 { g.size } else { share }).clamp(GROUP_MIN, left) };
            sizes.push(size);
            used += size;
        }
        sizes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default() -> Layout {
        let panels = [
            ("assistant".to_string(), Dock::Left, None),
            ("properties".to_string(), Dock::Right, Some(300.0)),
            ("info".to_string(), Dock::Right, None),
            ("timeline".to_string(), Dock::Bottom, None),
        ];
        Layout::default_for(&panels, "explorer")
    }

    #[test]
    fn the_default_is_the_references() {
        let l = default();
        assert_eq!(l.panels_in(Dock::Left), ["assistant"]);
        assert_eq!(l.right.groups.len(), 2);
        assert_eq!(l.group_sizes(Dock::Right, 750.0), [300.0, 450.0]);
        assert!(l.side.open && l.side.view == "explorer");
    }

    #[test]
    fn panels_move_join_and_come_back() {
        let mut l = default();
        // Info joins Properties as a tab.
        l.place("info", Drop::Join(Dock::Right, 0));
        assert_eq!(l.right.groups.len(), 1);
        assert_eq!(l.right.groups[0].panels, ["properties", "info"]);
        assert_eq!(l.right.groups[0].active, 1);
        // The Timeline moves to the left dock as a new group above the Assistant.
        l.place("timeline", Drop::NewGroup(Dock::Left, 0));
        assert_eq!(l.panels_in(Dock::Left), ["timeline", "assistant"]);
        assert!(l.bottom.is_empty());
        // Closed, then reopened in its own dock.
        l.close("timeline");
        assert!(!l.shows("timeline"));
        l.reopen("timeline", Dock::Bottom, None);
        assert_eq!(l.find("timeline"), Some((Dock::Bottom, 0)));
        // Moving a lone group's panel to a later place in its own dock.
        let mut l = default();
        l.place("properties", Drop::NewGroup(Dock::Right, 2));
        assert_eq!(l.panels_in(Dock::Right), ["info", "properties"]);
    }

    #[test]
    fn group_sizes_keep_every_group_its_least() {
        let l = default();
        assert_eq!(l.group_sizes(Dock::Right, 300.0), [220.0, 80.0]);
        let sizes = l.group_sizes(Dock::Right, 150.0);
        assert!(sizes.iter().all(|s| *s >= 70.0), "{sizes:?}");
    }

    #[test]
    fn a_layout_reads_back_from_json() {
        let l = default();
        let text = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<Layout>(&text).unwrap(), l);
    }
}
