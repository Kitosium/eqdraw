use super::{App, Document, ExprId, Focus, History, PathBuf, Sliders, ToastKind};
use crate::chrome::TabLabel;

const MAX_TABS: usize = 32;

#[derive(Debug, Default)]
pub(super) struct FileTab {
    document: Document,
    history: History,
    path: Option<PathBuf>,
    dirty: bool,
    focus: Focus,
    input: String,
    caret: usize,
    editing: Option<ExprId>,
    blank_draft: bool,
    selected: usize,
    sliders: Sliders,
}

impl FileTab {
    fn swap(&mut self, app: &mut App) {
        use std::mem::swap;
        swap(&mut self.document, &mut app.document);
        swap(&mut self.history, &mut app.history);
        swap(&mut self.path, &mut app.path);
        swap(&mut self.dirty, &mut app.dirty);
        swap(&mut self.focus, &mut app.focus);
        swap(&mut self.input, &mut app.input);
        swap(&mut self.caret, &mut app.caret);
        swap(&mut self.editing, &mut app.editing);
        swap(&mut self.blank_draft, &mut app.blank_draft);
        swap(&mut self.selected, &mut app.selected);
        swap(&mut self.sliders, &mut app.sliders);
    }

    pub(super) fn unsaved(&self) -> bool {
        self.dirty || !self.input.trim().is_empty()
    }
}

impl App {
    pub(super) fn tab_labels(&self) -> Vec<TabLabel<'_>> {
        self.file_tabs
            .iter()
            .map(|tab| match tab {
                Some(tab) => TabLabel {
                    title: &tab.document.title,
                    dirty: tab.unsaved(),
                },
                None => TabLabel {
                    title: &self.document.title,
                    dirty: self.active_tab_unsaved(),
                },
            })
            .collect()
    }

    pub(super) fn active_tab_unsaved(&self) -> bool {
        self.dirty || !self.input.trim().is_empty()
    }

    pub(super) fn new_file_tab(&mut self) {
        if self.file_tabs.len() == MAX_TABS {
            self.notify("too many tabs open", ToastKind::Warning);
            return;
        }
        let index = self.file_tabs.len();
        self.file_tabs.push(Some(FileTab::default()));
        self.switch_file_tab(index);
    }

    pub(super) fn cycle_file_tab(&mut self, backwards: bool) {
        let n = self.file_tabs.len();
        let index = (self.active_tab + if backwards { n - 1 } else { 1 }) % n;
        self.switch_file_tab(index);
    }

    pub(super) fn switch_file_tab(&mut self, index: usize) {
        let Some(mut tab) = self.file_tabs.get_mut(index).and_then(Option::take) else {
            return;
        };
        self.sliders.pause_all();
        tab.swap(self);
        self.file_tabs[self.active_tab] = Some(tab);
        self.active_tab = index;
        self.graph_cache = crate::graph::GraphCache::new();
        self.dragging = None;
        self.toast = None;
        self.confirm_quit = false;
    }

    pub(super) fn close_file_tab(&mut self) {
        if self.active_tab_unsaved() {
            self.notify("save this tab before closing it", ToastKind::Warning);
            return;
        }
        let closing = self.active_tab;
        if self.file_tabs.len() == 1 {
            FileTab::default().swap(self);
            self.graph_cache = crate::graph::GraphCache::new();
            self.dragging = None;
            self.toast = None;
            return;
        }
        let next = if closing + 1 < self.file_tabs.len() {
            closing + 1
        } else {
            closing - 1
        };
        self.switch_file_tab(next);
        self.file_tabs.remove(closing);
        if closing < self.active_tab {
            self.active_tab -= 1;
        }
    }
}
