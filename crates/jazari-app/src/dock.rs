//! The dock: which panels exist, the default layout, and the tab viewer that
//! draws each panel.

use eframe::{egui, egui_wgpu};
use egui_dock::{DockState, NodeIndex, TabViewer, Translations};
use serde::{Deserialize, Serialize};

use crate::panels;
use crate::workspace::Workspace;

/// A panel of the dock. The names are stored in the saved layout, so keep
/// them stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tab {
    /// The stage view.
    Stage,
    /// The timeline.
    Timeline,
    /// The library.
    Library,
    /// Document, layer and frame properties.
    Properties,
    /// The selected frame's script.
    Actions,
    /// Traces and diagnostics.
    Output,
    /// The Test Movie player.
    TestMovie,
    /// The drawing tools and colours.
    Tools,
}

impl Tab {
    /// Every panel, in Window-menu order.
    pub const ALL: [Tab; 8] = [
        Tab::Tools,
        Tab::Stage,
        Tab::Timeline,
        Tab::Library,
        Tab::Properties,
        Tab::Actions,
        Tab::Output,
        Tab::TestMovie,
    ];

    /// The panel's title.
    pub fn title(self) -> &'static str {
        match self {
            Tab::Stage => tr!("tab.stage"),
            Tab::Timeline => tr!("tab.timeline"),
            Tab::Library => tr!("tab.library"),
            Tab::Properties => tr!("tab.properties"),
            Tab::Actions => tr!("tab.actions"),
            Tab::Output => tr!("tab.output"),
            Tab::TestMovie => tr!("tab.test_movie"),
            Tab::Tools => tr!("tab.tools"),
        }
    }
}

/// The version of the default layout. A saved layout from before a
/// version gets that version's new panels added ([`restore`]).
pub const LAYOUT_VERSION: u32 = 2;

/// Share of the window's width the Tools panel starts with (two columns
/// of tool buttons, as in Flash 8).
const TOOLS_FRACTION: f32 = 0.055;

/// The narrowest a panel can be dragged, in points: the Tools panel's two
/// columns of buttons.
pub const MIN_PANEL_SIZE: f32 = 64.0;

/// The default layout: the Tools panel along the start; the timeline on
/// top; the stage (with Test Movie behind it) in the middle with the
/// library and properties at its end; actions and output along the bottom.
pub fn default_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Stage, Tab::TestMovie]);
    let surface = dock.main_surface_mut();
    // egui_dock gives `fraction` to the first child (the top or left one),
    // whichever is new: here the timeline gets the top third.
    let [center, _timeline] = surface.split_above(NodeIndex::root(), 0.33, vec![Tab::Timeline]);
    let [center, bottom] = surface.split_below(center, 0.66, vec![Tab::Actions]);
    let [_actions, _output] = surface.split_right(bottom, 0.45, vec![Tab::Output]);
    let [_stage, side] = surface.split_right(center, 0.70, vec![Tab::Library]);
    let [_library, _properties] = surface.split_below(side, 0.5, vec![Tab::Properties]);
    insert_tools(&mut dock);
    dock.with_translations(translations())
}

/// Adds the Tools panel along the start of the window, the full height
/// (as Flash 8 has it). The start is the left in a left-to-right layout.
///
/// Its tab bar is hidden, as a narrow column has no room for one (the
/// Window menu shows and closes it; egui_dock's handle at its top brings the
/// tab bar back).
pub fn insert_tools(dock: &mut DockState<Tab>) {
    // When every panel has been moved into a window, the main surface has
    // nothing to split: the Tools panel becomes its only leaf.
    let splittable = dock
        .iter_surfaces()
        .next()
        .and_then(|s| s.node_tree())
        .and_then(|t| t.root_node())
        .is_some_and(|n| n.is_parent() || n.tabs_count() > 0);
    if !splittable {
        dock.push_to_first_leaf(Tab::Tools);
        return;
    }
    let surface = dock.main_surface_mut();
    // `fraction` goes to the first (left) child, the new one.
    let [_, tools] = surface.split_left(NodeIndex::root(), TOOLS_FRACTION, vec![Tab::Tools]);
    surface[tools].set_tab_bar_hidden(true);
}

/// egui_dock's own labels, through the string table.
pub fn translations() -> Translations {
    let mut t = Translations::english();
    t.tab_context_menu.close_button = tr!("dock.close").to_owned();
    t.tab_context_menu.eject_button = tr!("dock.eject").to_owned();
    t.tab_context_menu.hide_tab_bar_button = tr!("dock.hide_tab_bar").to_owned();
    t.tab_context_menu.show_tab_bar_button = tr!("dock.show_tab_bar").to_owned();
    t.leaf.close_button_disabled_tooltip = tr!("dock.close_disabled").to_owned();
    t.leaf.close_all_button = tr!("dock.close_window").to_owned();
    t.leaf.close_all_button_menu_hint = tr!("dock.close_window_menu_hint").to_owned();
    t.leaf.close_all_button_modifier_hint = tr!("dock.close_window_modifier_hint").to_owned();
    t.leaf.close_all_button_modifier_menu_hint =
        tr!("dock.close_window_modifier_menu_hint").to_owned();
    t.leaf.close_all_button_disabled_tooltip = tr!("dock.close_window_disabled").to_owned();
    t.leaf.minimize_button = tr!("dock.minimize").to_owned();
    t.leaf.minimize_button_menu_hint = tr!("dock.minimize_menu_hint").to_owned();
    t.leaf.minimize_button_modifier_hint = tr!("dock.minimize_modifier_hint").to_owned();
    t.leaf.minimize_button_modifier_menu_hint = tr!("dock.minimize_modifier_menu_hint").to_owned();
    t
}

/// A saved layout (of layout `version`, 1 when it was saved without one),
/// or the default one when there is none or it lacks the panels that
/// cannot be closed. A layout older than [`LAYOUT_VERSION`] gets the panels
/// added since (the Tools panel in version 2).
pub fn restore(saved: Option<DockState<Tab>>, version: u32) -> DockState<Tab> {
    match saved {
        Some(mut dock)
            if dock.find_tab(&Tab::Stage).is_some() && dock.find_tab(&Tab::Timeline).is_some() =>
        {
            if version < 2 && dock.find_tab(&Tab::Tools).is_none() {
                insert_tools(&mut dock);
            }
            dock.with_translations(translations())
        }
        _ => default_layout(),
    }
}

/// Brings `tab` to the front, adding it back if it was closed (Test Movie
/// next to the stage, the rest in the focused leaf).
pub fn focus(dock: &mut DockState<Tab>, tab: Tab) {
    if dock.find_tab(&tab).is_none() {
        if tab == Tab::Tools {
            insert_tools(dock);
        } else {
            add(dock, tab);
        }
    }
    if let Some(path) = dock.find_tab(&tab) {
        let _ = dock.set_active_tab(path);
        dock.set_focused_node_and_surface(path.node_path());
    }
}

/// Shows or closes a panel (Window menu).
pub fn toggle(dock: &mut DockState<Tab>, tab: Tab) {
    match dock.find_tab(&tab) {
        Some(path) if !matches!(tab, Tab::Stage | Tab::Timeline) => {
            dock.remove_tab(path);
        }
        Some(_) => focus(dock, tab),
        None => focus(dock, tab),
    }
}

fn add(dock: &mut DockState<Tab>, tab: Tab) {
    let anchor = match tab {
        Tab::TestMovie => Tab::Stage,
        Tab::Actions => Tab::Output,
        Tab::Output => Tab::Actions,
        Tab::Library => Tab::Properties,
        Tab::Properties => Tab::Library,
        Tab::Stage | Tab::Timeline | Tab::Tools => Tab::Stage,
    };
    match dock.find_tab(&anchor) {
        Some(path) => {
            if let Ok(leaf) = dock.leaf_mut(path.node_path()) {
                leaf.append_tab(tab);
            }
        }
        None => dock.push_to_first_leaf(tab),
    }
}

/// Draws the panels.
pub struct Viewer<'a> {
    /// The application state.
    pub ws: &'a mut Workspace,
    /// eframe's wgpu state, for the players' textures.
    pub rs: Option<&'a egui_wgpu::RenderState>,
}

impl TabViewer for Viewer<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::new(("jazari-tab", *tab))
    }

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        match tab {
            Tab::Stage => panels::stage::show(ui, self.ws, self.rs),
            Tab::Timeline => panels::timeline::show(ui, self.ws),
            Tab::Library => panels::library::show(ui, self.ws),
            Tab::Properties => panels::properties::show(ui, self.ws),
            Tab::Actions => panels::actions::show(ui, self.ws),
            Tab::Output => panels::output::show(ui, self.ws),
            Tab::TestMovie => panels::test_movie::show(ui, self.ws, self.rs),
            Tab::Tools => panels::tools::show(ui, self.ws),
        }
    }

    fn is_closeable(&self, tab: &Tab) -> bool {
        !matches!(tab, Tab::Stage | Tab::Timeline)
    }

    fn scroll_bars(&self, _tab: &Tab) -> [bool; 2] {
        // Every panel manages its own scrolling.
        [false, false]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_layout_has_every_panel_once() {
        let dock = default_layout();
        for tab in Tab::ALL {
            let count = dock.iter_all_tabs().filter(|(_, t)| **t == tab).count();
            assert_eq!(count, 1, "{tab:?}");
        }
    }

    #[test]
    fn closed_panels_come_back_and_fixed_ones_stay() {
        let mut dock = default_layout();
        toggle(&mut dock, Tab::Library);
        assert!(dock.find_tab(&Tab::Library).is_none());
        toggle(&mut dock, Tab::Stage);
        assert!(dock.find_tab(&Tab::Stage).is_some());
        focus(&mut dock, Tab::Library);
        assert!(dock.find_tab(&Tab::Library).is_some());
        let mut dock = default_layout();
        if let Some(p) = dock.find_tab(&Tab::TestMovie) {
            dock.remove_tab(p);
        }
        focus(&mut dock, Tab::TestMovie);
        let movie = dock.find_tab(&Tab::TestMovie).expect("added back");
        let stage = dock.find_tab(&Tab::Stage).expect("stage");
        assert_eq!(movie.node_path(), stage.node_path(), "next to the stage");
    }

    #[test]
    fn bad_saved_layouts_are_replaced() {
        assert!(
            restore(None, LAYOUT_VERSION)
                .find_tab(&Tab::Stage)
                .is_some()
        );
        let only_output = DockState::new(vec![Tab::Output]);
        let restored = restore(Some(only_output), LAYOUT_VERSION);
        assert!(restored.find_tab(&Tab::Timeline).is_some());
        let good = restore(Some(default_layout()), LAYOUT_VERSION);
        assert_eq!(good.iter_all_tabs().count(), Tab::ALL.len());
        assert_eq!(
            good.translations.tab_context_menu.close_button,
            tr!("dock.close")
        );
    }

    /// A layout saved before the Tools panel existed: the panel is added
    /// once, along the start, the full height.
    fn version_1_layout() -> DockState<Tab> {
        let mut dock = default_layout();
        if let Some(p) = dock.find_tab(&Tab::Tools) {
            dock.remove_tab(p);
        }
        dock
    }

    #[test]
    fn old_layouts_get_the_tools_panel_once() {
        let old = version_1_layout();
        assert!(old.find_tab(&Tab::Tools).is_none());
        let restored = restore(Some(old), 1);
        assert!(restored.find_tab(&Tab::Tools).is_some());
        assert_eq!(restored.iter_all_tabs().count(), Tab::ALL.len());
        let again = restore(Some(restored), LAYOUT_VERSION);
        assert_eq!(
            again
                .iter_all_tabs()
                .filter(|(_, t)| **t == Tab::Tools)
                .count(),
            1
        );
    }

    #[test]
    fn a_tools_panel_closed_in_a_current_layout_stays_closed() {
        let closed = version_1_layout();
        let restored = restore(Some(closed), LAYOUT_VERSION);
        assert!(restored.find_tab(&Tab::Tools).is_none());
    }

    #[test]
    fn the_tools_panel_is_along_the_start_and_comes_back_there() {
        let dock = default_layout();
        let tools = dock.find_tab(&Tab::Tools).expect("tools");
        let stage = dock.find_tab(&Tab::Stage).expect("stage");
        assert_ne!(tools.node_path(), stage.node_path(), "a column of its own");
        let mut dock = default_layout();
        toggle(&mut dock, Tab::Tools);
        assert!(dock.find_tab(&Tab::Tools).is_none(), "closeable");
        toggle(&mut dock, Tab::Tools);
        let back = dock.find_tab(&Tab::Tools).expect("added back");
        let stage = dock.find_tab(&Tab::Stage).expect("stage");
        assert_ne!(back.node_path(), stage.node_path());
    }

    #[test]
    fn the_tools_panel_comes_back_when_every_panel_is_in_a_window() {
        // egui_dock empties the main surface when its last tab is dragged
        // into a window, or leaves a leaf without tabs.
        for main in [egui_dock::Tree::default(), egui_dock::Tree::new(vec![])] {
            let mut dock = default_layout();
            *dock.main_surface_mut() = main;
            assert!(dock.find_tab(&Tab::Tools).is_none());
            focus(&mut dock, Tab::Tools);
            assert!(dock.find_tab(&Tab::Tools).is_some());
        }
    }

    #[test]
    fn every_tab_has_a_title() {
        for tab in Tab::ALL {
            assert!(!tab.title().is_empty(), "{tab:?}");
        }
    }
}
