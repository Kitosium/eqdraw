//! interactive session state and rendering

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::animation::Sliders;
mod save;
use eqdraw_core::model::{Document, ExprId, ExpressionKind, Flavour, History, MAX_SOURCE_LEN};
use eqdraw_core::plot::Viewport;
use eqdraw_term::cell::Surface;
use eqdraw_term::input::{Event, MouseKind};
use eqdraw_term::width::WidthMode;

use crate::action::{self, Action};
use crate::chrome::{self, InputView, ToastKind};
use crate::layout::{Layout, Rect};
use crate::theme::{Theme, Token};
use crate::widgets::Painter;

/// how long a toast stays on screen.
pub const TOAST_LIFETIME: Duration = Duration::from_millis(2_500);
/// which region receives keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    /// the inline expression editor (hidden until the first character).
    #[default]
    Input,
    /// the expression list.
    List,
    /// the plot.
    Graph,
}

impl Focus {
    /// cycles forward: editor → list → graph → editor.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Input => Self::List,
            Self::List => Self::Graph,
            Self::Graph => Self::Input,
        }
    }

    /// cycles backward.
    #[must_use]
    pub const fn previous(self) -> Self {
        match self {
            Self::Input => Self::Graph,
            Self::List => Self::Input,
            Self::Graph => Self::List,
        }
    }
}

#[derive(Clone, Debug)]
struct Toast {
    text: String,
    kind: ToastKind,
    born: Instant,
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Overlay {
    #[default]
    None,
    Help,
    Save(save::SaveDialog),
}

/// the whole interactive session.
#[derive(Debug)]
pub struct App {
    document: Document,
    history: History,
    path: Option<PathBuf>,
    dirty: bool,
    focus: Focus,
    input: String,
    caret: usize,
    editing: Option<ExprId>,
    selected: usize,
    clipboard: String,
    theme: Theme,
    mode: WidthMode,
    ascii: bool,
    toast: Option<Toast>,
    overlay: Overlay,
    layout: Layout,
    graph_cache: crate::graph::GraphCache,
    sliders: Sliders,
    dragging: Option<(ExprId, Rect)>,
    confirm_quit: bool,
    quit: bool,
}

impl App {
    /// creates an application around a document.
    #[must_use]
    pub fn new(document: Document, theme: Theme, ascii: bool, mode: WidthMode) -> Self {
        Self {
            document,
            history: History::new(),
            path: None,
            dirty: false,
            focus: Focus::Input,
            input: String::new(),
            caret: 0,
            editing: None,
            selected: 0,
            clipboard: String::new(),
            theme,
            mode,
            ascii,
            toast: None,
            overlay: Overlay::None,
            layout: Layout::for_size(1, 1),
            graph_cache: crate::graph::GraphCache::new(),
            sliders: Sliders::default(),
            dragging: None,
            confirm_quit: false,
            quit: false,
        }
    }

    /// the document being edited.
    #[must_use]
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// current save path, if assigned
    #[must_use]
    pub fn path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    /// sets the file the session saves to.
    pub fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    /// the index of the selected expression.
    #[must_use]
    pub const fn selected(&self) -> usize {
        self.selected
    }

    /// the current editor text.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// the caret as a byte offset into [`App::input`].
    #[must_use]
    pub const fn caret(&self) -> usize {
        self.caret
    }

    /// the card currently being edited, if any.
    #[must_use]
    pub const fn editing(&self) -> Option<ExprId> {
        self.editing
    }

    /// the focused region.
    #[must_use]
    pub const fn focus(&self) -> Focus {
        self.focus
    }

    /// the active theme.
    #[must_use]
    pub const fn theme(&self) -> Theme {
        self.theme
    }

    /// the active width mode.
    #[must_use]
    pub const fn width_mode(&self) -> WidthMode {
        self.mode
    }

    /// whether glyphs are forced to ASCII.
    #[must_use]
    pub const fn ascii(&self) -> bool {
        self.ascii
    }

    /// whether the document has unsaved changes.
    #[must_use]
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// marks the document dirty, for changes made before the app was built
    /// (for example expressions passed on the command line).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// the current toast text, if one is alive.
    #[must_use]
    pub fn toast_text(&self) -> Option<&str> {
        self.toast.as_ref().map(|toast| toast.text.as_str())
    }

    /// whether the event loop should stop.
    #[must_use]
    pub const fn should_quit(&self) -> bool {
        self.quit
    }

    /// whether a modal is open.
    #[must_use]
    pub const fn overlay_open(&self) -> bool {
        !matches!(self.overlay, Overlay::None)
    }

    /// number of visible curves, for the hint line and tests.
    #[must_use]
    pub fn series_count(&self) -> usize {
        self.document
            .expressions
            .iter()
            .filter(|expression| expression.visible && expression.kind.is_plottable())
            .count()
    }

    /// earliest clock deadline, or `None` while all sliders are paused.
    #[must_use]
    pub fn animation_deadline(&self) -> Option<Instant> {
        self.sliders.deadline()
    }

    /// advance playback and toasts; return whether a redraw is needed
    pub fn tick(&mut self, now: Instant) -> bool {
        let changed = self.sliders.tick(now);
        if self
            .toast
            .as_ref()
            .is_some_and(|toast| now.saturating_duration_since(toast.born) >= TOAST_LIFETIME)
        {
            self.toast = None;
            return true;
        }
        changed
    }

    /// handles one decoded event.
    pub fn handle(&mut self, event: &Event) {
        if let Event::Mouse(mouse) = event {
            match mouse.kind {
                MouseKind::Press => {
                    self.dragging = None;
                    self.click_at(mouse.x, mouse.y);
                    return;
                }
                MouseKind::Drag => {
                    self.drag_slider(mouse.x);
                    return;
                }
                MouseKind::Release => {
                    self.dragging = None;
                    return;
                }
                _ => {}
            }
        }
        self.dispatch(action::map(event));
    }

    fn click_at(&mut self, x: u16, y: u16) {
        if matches!(self.overlay, Overlay::Save(_)) {
            let (_, cancel, save) = chrome::save_layout(self.layout.screen);
            if cancel.contains(x, y) {
                self.dispatch(Action::Cancel);
            }
            if save.contains(x, y) {
                self.dispatch(Action::Submit);
            }
            return;
        }
        if self.overlay != Overlay::None {
            return;
        }
        let layout = self.layout;
        if layout
            .tabs
            .and_then(chrome::save_button)
            .is_some_and(|button| button.contains(x, y))
        {
            self.dispatch(Action::Save);
            return;
        }
        if let Some(tabs) = layout.tabs
            && tabs.contains(x, y)
            && tabs.width >= 8
            && (tabs.right() - 4..tabs.right() - 1).contains(&x)
        {
            if !self.input.trim().is_empty() {
                self.focus = Focus::Input;
                self.submit();
            }
            self.focus = Focus::Input;
            return;
        }
        let on_list = layout.list.contains(x, y);
        let on_graph = layout.graph.contains(x, y);
        if !on_list && !on_graph {
            return;
        }

        let length = self.document.expressions.len();
        let selected = self.selected.min(length.saturating_sub(1));
        let draft = self.editing.is_none() && !self.input.trim().is_empty();
        let hit = if on_list {
            chrome::card_at_with_draft(layout.list, &self.document, selected, y, draft)
        } else {
            None
        };

        if on_list && hit.is_none() {
            return;
        }
        let editing_card = self.editing.is_some_and(|id| {
            hit.is_some_and(|index| {
                self.document
                    .expressions
                    .get(index)
                    .is_some_and(|expression| expression.id == id)
            })
        });
        let on_editor = hit.is_some_and(|index| index >= length);
        if on_editor {
            let on_draft = draft && hit == Some(length);
            self.focus = Focus::Input;
            if !on_draft && !self.input.trim().is_empty() {
                self.submit();
            }
            return;
        }
        if self.focus == Focus::Input && editing_card {
            return;
        }

        let hit_track = hit.and_then(|index| {
            self.document.expressions.get(index)?.slider()?;
            chrome::slider_track(layout.list, &self.document, selected, index, draft)
        });
        let was_list = self.focus == Focus::List;
        if self.focus == Focus::Input && !self.input.trim().is_empty() {
            self.submit();
        }
        if on_graph {
            self.focus = Focus::Graph;
            return;
        }

        self.focus = Focus::List;
        let Some(index) = hit else {
            return;
        };
        let column = chrome::card_column(layout.list);
        if x == column.x && self.document.expressions[index].kind.takes_slot() {
            self.selected = index;
            self.cycle_colour(true);
            return;
        }
        if let Some(bar) = hit_track {
            let expression = &self.document.expressions[index];
            if bar.contains(x, y) {
                self.dragging = Some((expression.id, bar));
                self.selected = index;
                self.drag_slider(x);
                return;
            }
            if y == bar.y && (column.x + 2..=column.x + 3).contains(&x) {
                self.selected = index;
                self.slider_key(&Action::Insert(' '));
                return;
            }
        }
        if was_list && self.selected == index && self.editing.is_none() {
            self.begin_edit();
            return;
        }
        self.selected = index;
    }

    fn drag_slider(&mut self, x: u16) {
        if self.overlay == Overlay::None
            && let Some((id, bar)) = self.dragging
            && let Some((range, _)) = self.document.get(id).and_then(|expr| expr.slider())
        {
            let fraction = f64::from(x.saturating_sub(bar.x)) / f64::from(bar.width - 1);
            self.sliders.set_value(id, range.at(fraction));
        }
    }

    fn slider_key(&mut self, action: &Action) -> bool {
        let Some(expression) = self.document.expressions.get(self.selected) else {
            return false;
        };
        let Some((range, initial)) = expression.slider() else {
            return false;
        };
        let id = expression.id;
        match action {
            Action::Insert(' ') | Action::ToggleVisible => {
                self.sliders.toggle(id, range, initial, Instant::now())
            }
            Action::Left | Action::Right => {
                let value = self.sliders.preview.get(&id).copied().unwrap_or(initial);
                self.sliders
                    .set_value(id, range.nudge(value, *action == Action::Right));
            }
            Action::Insert(ch @ ('[' | ']')) => {
                let speed =
                    self.sliders
                        .change_speed(id, range, initial, *ch == ']', Instant::now());
                self.notify(format!("speed {speed}x"), ToastKind::Success);
            }
            Action::Insert('m') => {
                let mode = self.sliders.cycle_mode(id, range, initial);
                self.notify(format!("mode: {mode}"), ToastKind::Success);
            }
            _ => return false,
        }
        true
    }

    /// applies one action.
    pub fn dispatch(&mut self, action: Action) {
        if action != Action::Quit {
            self.confirm_quit = false;
        }
        if matches!(self.overlay, Overlay::Save(_)) {
            self.save_action(action);
            return;
        }
        if self.focus == Focus::List
            && self.overlay == Overlay::None
            && self.editing.is_none()
            && self.input.is_empty()
            && self.slider_key(&action)
        {
            return;
        }
        match action {
            Action::None => {}
            Action::Quit => self.request_quit(),
            Action::Cancel => self.cancel(),
            Action::Help => self.toggle_help(),
            Action::Insert(ch) => {
                let help_key = ch == '?'
                    && (self.overlay == Overlay::Help
                        || (self.overlay == Overlay::None
                            && self.input.is_empty()
                            && self.editing.is_none()));
                if help_key {
                    self.toggle_help();
                    return;
                }
                if !matches!(self.overlay, Overlay::None) {
                    return;
                }
                if self.focus == Focus::List && self.input.is_empty() && self.editing.is_none() {
                    match ch {
                        ' ' => return self.toggle_visible(),
                        'c' | 'C' => return self.cycle_colour(ch == 'c'),
                        _ => {}
                    }
                }
                self.insert_text(&ch.to_string());
            }
            Action::Paste(text) => {
                if matches!(self.overlay, Overlay::None) {
                    self.insert_text(&text);
                }
            }
            Action::Backspace => self.backspace(),
            Action::Delete => {
                if self.focus == Focus::List {
                    self.delete_selected();
                } else {
                    self.delete_forward();
                }
            }
            Action::Left => self.move_caret(-1),
            Action::Right => self.move_caret(1),
            Action::Home => self.caret = 0,
            Action::End => self.caret = self.input.len(),
            Action::Submit => self.submit(),
            Action::NextField => self.focus = self.focus.next(),
            Action::PreviousField => self.focus = self.focus.previous(),
            Action::SelectPrevious => self.select_offset(-1),
            Action::SelectNext => self.select_offset(1),
            Action::ToggleVisible => self.toggle_visible(),
            Action::ZoomIn => self.zoom(1.25),
            Action::ZoomOut => self.zoom(1.0 / 1.25),
            Action::PanLeft => self.pan(-0.1, 0.0),
            Action::PanRight => self.pan(0.1, 0.0),
            Action::PanUp => self.pan(0.0, 0.1),
            Action::PanDown => self.pan(0.0, -0.1),
            Action::ResetView => self.reset_view(),
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::Copy => self.copy(),
            Action::Cut => self.cut(),
            Action::PasteClipboard => {
                let text = self.clipboard.clone();
                self.insert_text(&text);
            }
            Action::Save | Action::SaveAs => self.save(action == Action::SaveAs),
            Action::NewExpression => {
                self.begin_new();
            }
            Action::DeleteExpression => {
                self.focus = Focus::List;
                self.delete_selected();
            }
            Action::ToggleGrid => self.toggle_grid(),
            Action::CycleTheme => self.cycle_theme(),
        }
    }

    /// renders the whole frame into `surface`.
    pub fn draw(&mut self, surface: &mut Surface) {
        self.draw_with_aspect(surface, 2.0);
    }

    /// renders using the physical height/width ratio of the current terminal font.
    pub fn draw_with_aspect(&mut self, surface: &mut Surface, aspect: f64) {
        let cols = surface.cols();
        let rows = surface.rows();
        let layout = Layout::for_size(cols, rows);
        self.layout = layout;
        let mut painter =
            Painter::new(surface, self.theme, self.mode, self.ascii).with_cell_aspect(aspect);
        painter.fill(Rect::new(0, 0, cols, rows), Token::BgBase);

        chrome::tabs(&mut painter, &layout, &self.document);

        let selected = self
            .selected
            .min(self.document.expressions.len().saturating_sub(1));
        let input = InputView {
            text: &self.input,
            caret: self.caret,
            focused: self.focus == Focus::Input,
        };
        chrome::list_with_sliders(
            &mut painter,
            layout.list,
            &self.document,
            selected,
            self.editing,
            &input,
            &self.sliders,
        );
        self.graph_cache.draw_preview(
            &mut painter,
            layout.graph,
            &self.document,
            &self.sliders.preview,
        );

        if let Some(hint) = layout.hint {
            chrome::hint(&mut painter, hint, &self.document, layout.graph);
        }
        if self.overlay == Overlay::None
            && let Some(toast) = &self.toast
        {
            let area = layout.toast_area();
            if !area.is_empty() {
                chrome::toast(&mut painter, area, &toast.text, toast.kind);
            }
        }
        match &self.overlay {
            Overlay::Help => chrome::help(&mut painter, layout.screen),
            Overlay::Save(dialog) => chrome::save_dialog(
                &mut painter,
                layout.screen,
                &InputView {
                    text: &dialog.name,
                    caret: dialog.caret,
                    focused: true,
                },
                dialog.message.as_deref(),
                dialog.overwrite,
            ),
            Overlay::None => {}
        }
    }

    fn request_quit(&mut self) {
        if self.dirty && !self.confirm_quit {
            self.confirm_quit = true;
            self.notify("unsaved changes: ctrl+q again to quit", ToastKind::Warning);
            return;
        }
        self.quit = true;
    }

    fn notify(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            born: Instant::now(),
        });
    }

    fn cancel(&mut self) {
        if self.overlay != Overlay::None {
            self.overlay = Overlay::None;
            return;
        }
        if self.editing.is_some() {
            self.editing = None;
            self.input.clear();
            self.caret = 0;
            self.focus = Focus::List;
            return;
        }
        if self.focus == Focus::Input {
            self.focus = Focus::List;
        }
    }

    fn toggle_help(&mut self) {
        self.overlay = if self.overlay == Overlay::Help {
            Overlay::None
        } else {
            Overlay::Help
        };
    }

    fn insert_text(&mut self, text: &str) {
        self.focus = Focus::Input;
        for ch in text.chars() {
            if ch.is_control() {
                if ch == '\n' || ch == '\r' || ch == '\t' {
                    self.push_char(' ');
                }
                continue;
            }
            self.push_char(ch);
        }
    }

    fn push_char(&mut self, ch: char) {
        if self.input.len() + ch.len_utf8() > MAX_SOURCE_LEN {
            self.notify("expression is too long", ToastKind::Warning);
            return;
        }
        self.input.insert(self.caret, ch);
        self.caret += ch.len_utf8();
    }

    fn backspace(&mut self) {
        if self.focus != Focus::Input {
            self.focus = Focus::List;
            return;
        }
        if self.caret == 0 {
            return;
        }
        let previous = self.input[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index);
        self.input.replace_range(previous..self.caret, "");
        self.caret = previous;
        self.remove_blank_input();
    }

    fn delete_forward(&mut self) {
        if self.focus != Focus::Input || self.caret >= self.input.len() {
            return;
        }
        let next = self.input[self.caret..]
            .char_indices()
            .nth(1)
            .map_or(self.input.len(), |(index, _)| self.caret + index);
        self.input.replace_range(self.caret..next, "");
        self.remove_blank_input();
    }

    fn remove_blank_input(&mut self) {
        if !self.input.trim().is_empty() {
            return;
        }
        self.input.clear();
        self.caret = 0;
        if let Some(id) = self.editing.take() {
            self.remove_card(id);
        }
    }

    fn move_caret(&mut self, direction: i32) {
        if direction < 0 {
            let previous = self.input[..self.caret]
                .char_indices()
                .next_back()
                .map_or(0, |(index, _)| index);
            self.caret = previous;
        } else {
            let next = self.input[self.caret..]
                .char_indices()
                .nth(1)
                .map_or(self.input.len(), |(index, _)| self.caret + index);
            self.caret = next;
        }
    }

    fn submit(&mut self) {
        match self.focus {
            Focus::Graph => {
                self.focus = Focus::Input;
                return;
            }
            Focus::List => {
                self.begin_edit();
                return;
            }
            Focus::Input => {}
        }
        if matches!(self.overlay, Overlay::Help) {
            return;
        }
        let source = self.input.trim().to_owned();
        if source.is_empty() {
            self.remove_blank_input();
            return;
        }
        let target = self.editing.or_else(|| {
            let (lhs, rhs) = source.split_once('=')?;
            if rhs.starts_with('=') {
                return None;
            }
            let lhs = eqdraw_core::parser::canonical_name(lhs.trim());
            self.document.expressions.iter().rev().find_map(|expr| {
                matches!(&expr.kind, ExpressionKind::Slider { name, .. } if name == lhs)
                    .then_some(expr.id)
            })
        });
        if let Some(id) = target {
            let changed = self.edit_document(|document| {
                if document.set_source(id, &source) {
                    document.add_missing_sliders(id);
                }
            });
            self.sliders.remove(id);
            if changed {
                if let Some(index) = self
                    .document
                    .expressions
                    .iter()
                    .position(|expression| expression.id == id)
                {
                    self.selected = index;
                }
                self.notify("expression updated", ToastKind::Success);
            }
            self.editing = None;
            self.input.clear();
            self.caret = 0;
            return;
        }

        let before = self.document.clone();
        let id = self.document.add(&source);
        match id {
            Some(id) => {
                let created = self.document.add_missing_sliders(id);
                self.history.commit(&before);
                self.dirty = true;
                self.selected = self
                    .document
                    .expressions
                    .iter()
                    .position(|expression| expression.id == id)
                    .unwrap_or(0);
                self.input.clear();
                self.caret = 0;
                let has_error = self
                    .document
                    .get(id)
                    .is_some_and(|expression| expression.error.is_some());
                if has_error {
                    self.notify("added with an error", ToastKind::Warning);
                } else if let Some(index) = created {
                    self.selected = index;
                    self.notify("tab, space to play", ToastKind::Success);
                }
            }
            None => self.notify("document is full", ToastKind::Error),
        }
    }

    fn begin_edit(&mut self) {
        let Some(expression) = self.document.expressions.get(self.selected) else {
            return;
        };
        self.input = expression.source.clone();
        self.caret = self.input.len();
        self.editing = Some(expression.id);
        self.focus = Focus::Input;
    }

    fn begin_new(&mut self) {
        self.input.clear();
        self.caret = 0;
        self.editing = None;
        self.focus = Focus::Input;
    }

    fn select_offset(&mut self, offset: isize) {
        if self.document.expressions.is_empty() {
            return;
        }
        let length = isize::try_from(self.document.expressions.len()).unwrap_or(isize::MAX);
        let next = (isize::try_from(self.selected).unwrap_or(0) + offset).clamp(0, length - 1);
        self.selected = usize::try_from(next).unwrap_or(0);
    }

    fn selected_id(&self) -> Option<ExprId> {
        self.document
            .expressions
            .get(self.selected)
            .map(|expression| expression.id)
    }

    fn cycle_colour(&mut self, forward: bool) {
        let Some(expression) = self.document.expressions.get(self.selected) else {
            return;
        };
        if !expression.kind.takes_slot() {
            return;
        }
        let owner = crate::theme::colour_owner(&self.document, expression);
        let id = owner.id;
        let slot = owner.slot.max(1);
        let next = if forward {
            slot % 8 + 1
        } else {
            (slot - 1 + 7) % 8 + 1
        };
        self.edit_document(|document| {
            if let Some(curve) = document.get_mut(id) {
                curve.slot = next;
                curve.color_override = None;
            }
        });
    }

    fn toggle_visible(&mut self) {
        let Some(id) = self.selected_id() else {
            return;
        };
        let visible = self
            .document
            .get(id)
            .is_none_or(|expression| expression.visible);
        self.edit_document(|document| {
            if let Some(expression) = document.get_mut(id) {
                expression.visible = !visible;
            }
        });
        self.notify(
            if visible {
                "curve hidden"
            } else {
                "curve shown"
            },
            ToastKind::Success,
        );
    }

    fn delete_selected(&mut self) {
        let Some(id) = self.selected_id() else {
            self.notify("no expression to delete", ToastKind::Warning);
            return;
        };
        let source = self
            .document
            .get(id)
            .map(|expression| expression.source.clone())
            .unwrap_or_default();
        self.remove_card(id);
        self.clipboard = source;
        self.notify(
            "deleted (deleted text is in the clipboard)",
            ToastKind::Warning,
        );
    }

    fn remove_card(&mut self, id: ExprId) {
        self.edit_document(|document| {
            document.remove(id);
        });
        self.sliders.remove(id);
        self.dragging = None;
        if self.editing == Some(id) {
            self.begin_new();
        }
    }

    fn zoom(&mut self, factor: f64) {
        self.edit_document(|document| {
            let centre = (document.viewport.x_center(), document.viewport.y_center());
            document.viewport.zoom(factor, centre.0, centre.1);
        });
    }

    fn pan(&mut self, dx: f64, dy: f64) {
        self.edit_document(|document| {
            document.viewport.pan_frac(dx, dy);
        });
    }

    fn reset_view(&mut self) {
        self.edit_document(|document| {
            document.viewport = Viewport::default();
        });
        self.notify("view reset", ToastKind::Success);
    }

    fn toggle_grid(&mut self) {
        let enabled = self.document.settings.grid;
        self.edit_document(|document| {
            document.settings.grid = !enabled;
        });
        self.notify(
            if enabled { "grid off" } else { "grid on" },
            ToastKind::Success,
        );
    }

    fn cycle_theme(&mut self) {
        let current = self.theme.flavour();
        let index = Flavour::ALL
            .iter()
            .position(|flavour| *flavour == current)
            .unwrap_or(0);
        let next = Flavour::ALL[(index + 1) % Flavour::ALL.len()];
        self.theme = self.theme.with_flavour(next);
        self.edit_document(|document| {
            document.settings.theme = next;
            document.settings.theme_auto = false;
        });
        self.notify(format!("theme: {}", next.as_str()), ToastKind::Success);
    }

    fn undo(&mut self) {
        if let Some(previous) = self.history.undo(&self.document) {
            self.document = previous;
            self.sliders = Sliders::default();
            self.dragging = None;
            self.dirty = true;
            self.editing = None;
            self.selected = self
                .selected
                .min(self.document.expressions.len().saturating_sub(1));
            self.notify("undo", ToastKind::Success);
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.history.redo(&self.document) {
            self.document = next;
            self.sliders = Sliders::default();
            self.dragging = None;
            self.dirty = true;
            self.editing = None;
            self.selected = self
                .selected
                .min(self.document.expressions.len().saturating_sub(1));
            self.notify("redo", ToastKind::Success);
        }
    }

    fn copy(&mut self) {
        if self.focus == Focus::Input && !self.input.is_empty() {
            self.clipboard = self.input.clone();
        } else if let Some(expression) = self.document.expressions.get(self.selected) {
            self.clipboard = expression.source.clone();
        } else {
            self.notify("nothing to copy", ToastKind::Warning);
            return;
        }
        self.notify("copied", ToastKind::Success);
    }

    fn cut(&mut self) {
        if self.focus == Focus::Input {
            if !self.input.is_empty() {
                self.copy();
                self.input.clear();
                self.remove_blank_input();
            }
            return;
        }
        self.delete_selected();
    }

    fn edit_document(&mut self, change: impl FnOnce(&mut Document)) -> bool {
        let before = self.document.clone();
        change(&mut self.document);
        if self.document == before {
            return false;
        }
        self.history.commit(&before);
        self.dirty = true;
        self.selected = self
            .selected
            .min(self.document.expressions.len().saturating_sub(1));
        true
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new(
            Document::default(),
            Theme::new(Flavour::Mocha, eqdraw_term::color::ColorDepth::Truecolor),
            false,
            WidthMode::Auto,
        )
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{App, Focus, TOAST_LIFETIME};
    use crate::action::Action;
    use crate::layout::Layout;
    use crate::theme::{Theme, Token};
    use eqdraw_core::model::Document;
    use eqdraw_core::model::settings::Flavour;
    use eqdraw_term::cell::Surface;
    use eqdraw_term::color::ColorDepth;
    use eqdraw_term::input::{Event, Mods, MouseEvent, MouseKind};
    use eqdraw_term::width::WidthMode;
    use std::time::Instant;

    fn app() -> App {
        App::new(
            Document::new("test"),
            Theme::new(Flavour::Mocha, ColorDepth::Truecolor),
            false,
            WidthMode::Auto,
        )
    }

    fn app_with(expressions: &[&str]) -> App {
        let mut document = Document::new("test");
        for source in expressions {
            assert!(document.add(*source).is_some());
        }
        App::new(
            document,
            Theme::new(Flavour::Mocha, ColorDepth::Truecolor),
            false,
            WidthMode::Auto,
        )
    }

    fn type_text(app: &mut App, text: &str) {
        for ch in text.chars() {
            app.dispatch(Action::Insert(ch));
        }
    }

    fn screen(app: &mut App, width: u16, height: u16) -> Surface {
        let mut surface = Surface::new(width, height).expect("surface");
        app.draw(&mut surface);
        surface
    }

    fn text(surface: &Surface) -> String {
        let mut out = String::new();
        for row in 0..surface.rows() {
            out.push_str(&surface.row_text(row));
            out.push('\n');
        }
        out
    }

    fn is_line_glyph(ch: char) -> bool {
        matches!(
            ch,
            '─' | '│'
                | '┌'
                | '┐'
                | '└'
                | '┘'
                | '├'
                | '┤'
                | '┬'
                | '┴'
                | '┼'
                | '━'
                | '┃'
                | '╭'
                | '╮'
                | '╰'
                | '╯'
                | '═'
                | '║'
                | '╔'
                | '╗'
                | '╚'
                | '╝'
                | '—'
        )
    }

    fn line_glyph_in(
        surface: &Surface,
        area: crate::layout::Rect,
        rail: Option<u16>,
    ) -> Option<(u16, u16, char)> {
        for row in area.y..area.bottom() {
            for col in area.x..area.right() {
                if let Some(cell) = surface.get(i32::from(col), i32::from(row))
                    && is_line_glyph(cell.ch)
                {
                    if cell.ch == '┃' && rail == Some(col) {
                        continue;
                    }
                    return Some((col, row, cell.ch));
                }
            }
        }
        None
    }

    #[test]
    fn the_page_rows_around_the_panes_keep_the_page_background() {
        let mut app = app_with(&["y=sin(x)"]);
        let surface = screen(&mut app, 100, 30);
        let layout = Layout::for_size(100, 30);
        let base = app.theme().get(Token::BgBase);
        let tabs = layout.tabs.expect("tabs");
        assert_eq!(layout.list.y, tabs.bottom() + 1);
        for y in [tabs.bottom(), layout.hint.expect("hint").y - 1] {
            for x in 0..surface.cols() {
                let cell = surface.get(i32::from(x), i32::from(y)).expect("cell");
                assert_eq!(cell.bg, base, "page cell ({x}, {y})");
            }
        }
    }

    #[test]
    fn typing_and_submitting_adds_an_expression() {
        let mut app = app();
        type_text(&mut app, "y=sin(x)");
        assert_eq!(app.input(), "y=sin(x)");
        app.dispatch(Action::Submit);
        assert_eq!(app.document().expressions.len(), 1);
        assert_eq!(app.document().expressions[0].source, "y=sin(x)");
        assert!(app.input().is_empty());
        assert!(app.is_dirty());
        assert!(app.toast_text().is_none());
    }

    #[test]
    fn an_invalid_expression_is_kept_with_a_warning() {
        let mut app = app();
        type_text(&mut app, "y=sin(");
        app.dispatch(Action::Submit);
        assert_eq!(app.document().expressions.len(), 1);
        assert!(app.document().expressions[0].error.is_some());
        assert!(app.toast_text().is_some());
    }

    #[test]
    fn enter_on_the_list_edits_the_selected_card() {
        let mut app = app_with(&["y=sin(x)", "y=cos(x)"]);
        app.dispatch(Action::NextField);
        assert_eq!(app.focus(), Focus::List);
        app.dispatch(Action::SelectNext);
        app.dispatch(Action::Submit);
        assert_eq!(app.focus(), Focus::Input);
        assert_eq!(app.input(), "y=cos(x)");
        assert!(app.editing().is_some());

        app.dispatch(Action::Backspace);
        type_text(&mut app, ")");
        app.dispatch(Action::Submit);
        assert_eq!(app.document().expressions[1].source, "y=cos(x)");
        assert!(app.editing().is_none());
    }

    #[test]
    fn clearing_an_edit_removes_only_that_card_and_is_undoable() {
        for key in [Action::Backspace, Action::Delete, Action::Cut] {
            let mut app = app_with(&["π", "y=x"]);
            app.dispatch(Action::NextField);
            app.dispatch(Action::Submit);
            app.dispatch(Action::SelectNext);
            if key == Action::Delete {
                app.dispatch(Action::Home);
            }
            app.dispatch(key);
            assert!(app.input().is_empty());
            assert!(app.editing().is_none());
            assert_eq!(app.document().expressions.len(), 1);
            assert_eq!(app.document().expressions[0].source, "y=x");
            assert!(app.is_dirty());
            app.dispatch(Action::Undo);
            assert_eq!(app.document().expressions[0].source, "π");
            app.dispatch(Action::Redo);
            assert_eq!(app.document().expressions.len(), 1);
        }
    }

    #[test]
    fn empty_drafts_do_not_touch_history_or_leave_a_frame() {
        let mut app = app_with(&["y=x"]);
        let before = screen(&mut app, 100, 30);
        type_text(&mut app, " c");
        assert!(text(&screen(&mut app, 100, 30)).contains("enter to add"));
        app.dispatch(Action::Backspace);
        app.dispatch(Action::Submit);
        assert!(!app.is_dirty());
        assert!(app.toast_text().is_none());
        assert_eq!(text(&screen(&mut app, 100, 30)), text(&before));
    }

    #[test]
    fn backspace_deletes_a_whole_character() {
        let mut app = app();
        type_text(&mut app, "aπ");
        assert_eq!(app.caret(), 3);
        app.dispatch(Action::Backspace);
        assert_eq!(app.input(), "a");
        assert_eq!(app.caret(), 1);
    }

    #[test]
    fn delete_removes_the_character_after_the_caret() {
        let mut app = app();
        type_text(&mut app, "abc");
        app.dispatch(Action::Home);
        app.dispatch(Action::Delete);
        assert_eq!(app.input(), "bc");
        assert_eq!(app.caret(), 0);
    }

    #[test]
    fn caret_movement_respects_utf8_boundaries() {
        let mut app = app();
        type_text(&mut app, "πx");
        app.dispatch(Action::Home);
        assert_eq!(app.caret(), 0);
        app.dispatch(Action::Right);
        assert_eq!(app.caret(), 2);
        app.dispatch(Action::End);
        assert_eq!(app.caret(), 3);
        app.dispatch(Action::Left);
        assert_eq!(app.caret(), 2);
    }

    #[test]
    fn pasted_newlines_become_spaces() {
        let mut app = app();
        app.dispatch(Action::Paste(String::from("y=sin(x)\n")));
        assert_eq!(app.input(), "y=sin(x) ");
    }

    #[test]
    fn tab_cycles_all_three_regions() {
        let mut app = app();
        assert_eq!(app.focus(), Focus::Input);
        app.dispatch(Action::NextField);
        assert_eq!(app.focus(), Focus::List);
        app.dispatch(Action::NextField);
        assert_eq!(app.focus(), Focus::Graph);
        app.dispatch(Action::NextField);
        assert_eq!(app.focus(), Focus::Input);
        app.dispatch(Action::PreviousField);
        assert_eq!(app.focus(), Focus::Graph);
    }

    #[test]
    fn undo_and_redo_restore_the_document() {
        let mut app = app();
        type_text(&mut app, "y=sin(x)");
        app.dispatch(Action::Submit);
        assert_eq!(app.document().expressions.len(), 1);
        app.dispatch(Action::Undo);
        assert!(app.document().expressions.is_empty());
        app.dispatch(Action::Redo);
        assert_eq!(app.document().expressions.len(), 1);
    }

    #[test]
    fn deleting_the_selected_card_keeps_the_clipboard() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::NextField);
        app.dispatch(Action::Delete);
        assert!(app.document().expressions.is_empty());
        app.dispatch(Action::PasteClipboard);
        assert_eq!(app.input(), "y=sin(x)");
    }

    fn click(app: &mut App, x: u16, y: u16) {
        app.handle(&Event::Mouse(MouseEvent {
            x,
            y,
            kind: MouseKind::Press,
            mods: Mods::NONE,
        }));
    }

    #[test]
    fn unary_x_alias_creates_only_the_indexed_slider_without_a_hash() {
        let mut app = app();
        type_text(&mut app, "g(t)=t_1*x");
        app.dispatch(Action::Submit);
        assert_eq!(app.document.expressions.len(), 2);
        assert_eq!(app.document.expressions[1].source, "t_1=1");
        type_text(&mut app, "t_1=2");
        app.dispatch(Action::Submit);
        app.dispatch(Action::NextField);
        app.dispatch(Action::Submit);
        let body = text(&screen(&mut app, 100, 30));
        assert!(body.contains("t_1=2"));
        assert!(!body.contains("# t_1"));
    }

    #[test]
    fn typing_ax_creates_one_shared_slider_and_undo_removes_both_cards() {
        let mut app = app();
        type_text(&mut app, "y=ax+2");
        app.dispatch(Action::Submit);
        assert_eq!(app.document.expressions.len(), 2);
        assert_eq!(app.selected(), 1);
        assert_eq!(app.document.expressions[1].source, "a=1");
        type_text(&mut app, "a=-2 [-2,2,0.1]");
        app.dispatch(Action::Submit);
        assert_eq!(app.document.expressions.len(), 2);
        assert_eq!(app.document.expressions[1].slider_value, Some(-2.0));
        app.dispatch(Action::Undo);
        assert_eq!(app.document.expressions[1].source, "a=1");
        app.dispatch(Action::Undo);
        assert!(app.document.expressions.is_empty());
    }

    #[test]
    fn irrational_bounds_keep_their_source_spelling() {
        let mut app = app_with(&["a=0, [0; 2*pi]", "h(p)=p[-sqrt(2); π]"]);
        let body = text(&screen(&mut app, 120, 32));
        assert!(body.contains("a=0 [0; 2*pi]"));
        assert!(body.contains("h(p)=p [-sqrt(2); π]"));
    }

    #[test]
    fn custom_slider_starts_at_the_typed_value_then_plays_inside_its_range() {
        let mut app = app();
        type_text(&mut app, "t_1=1, [10, 20]");
        app.dispatch(Action::Submit);
        let id = app.document.expressions[0].id;
        type_text(&mut app, "y=t_1x");
        app.dispatch(Action::Submit);
        assert_eq!(app.document.expressions.len(), 2);
        assert!(text(&screen(&mut app, 100, 30)).contains("t_1=1 [10; 20]"));
        app.dispatch(Action::NextField);
        app.dispatch(Action::SelectPrevious);
        app.dispatch(Action::Insert(' '));
        assert_eq!(app.sliders.preview.get(&id), Some(&10.0));
        app.tick(app.animation_deadline().expect("playing") + std::time::Duration::from_secs(2));
        assert!((15.0..15.2).contains(&app.sliders.preview[&id]));
        assert_eq!(app.document.expressions[0].source, "t_1=1, [10, 20]");
    }

    #[test]
    fn slider_motion_changes_the_curve_but_creates_no_history_or_dirty_flag() {
        let mut app = app_with(&["a=-2 [-2,2,0.1]", "y=ax+2"]);
        let id = app.document.expressions[0].id;
        app.dispatch(Action::NextField);
        let first = screen(&mut app, 100, 30);
        app.dispatch(Action::Insert(' '));
        let deadline = app.animation_deadline().expect("playing");
        assert!(app.tick(deadline + std::time::Duration::from_secs(2)));
        let second = screen(&mut app, 100, 30);
        let graph = app.layout.graph;
        assert!((graph.y..graph.bottom()).any(|row| {
            first
                .row_text(row)
                .chars()
                .skip(usize::from(graph.x))
                .ne(second.row_text(row).chars().skip(usize::from(graph.x)))
        }));
        app.dispatch(Action::Insert(' '));
        assert_eq!(app.animation_deadline(), None);
        app.dispatch(Action::Right);
        assert!((app.sliders.preview[&id] - 0.1).abs() < 1e-12);
        assert!(!app.is_dirty());
        app.dispatch(Action::Undo);
        assert_eq!(app.document.expressions.len(), 2);
        app.dispatch(Action::Delete);
        assert!(!app.sliders.preview.contains_key(&id));
    }

    #[test]
    fn play_pause_is_clickable_next_to_the_track_and_not_on_the_formula() {
        let mut app = app_with(&["a=1", "y=ax"]);
        let initial = screen(&mut app, 100, 30);
        let bar = crate::chrome::slider_track(app.layout.list, app.document(), 0, 0, false)
            .expect("track");
        let x = bar.x - 3;
        assert!(initial.row_text(bar.y).contains('▶'));
        assert!(initial.row_text(bar.y).contains('●'));
        assert!(!initial.row_text(bar.y - 1).contains('▶'));
        click(&mut app, x, bar.y);
        assert!(app.animation_deadline().is_some());
        assert!(screen(&mut app, 100, 30).row_text(bar.y).contains("▮▮"));
        click(&mut app, x + 1, bar.y);
        assert!(app.animation_deadline().is_none());
        assert!(screen(&mut app, 100, 30).row_text(bar.y).contains('▶'));
    }

    #[test]
    fn prompt_below_a_draft_commits_it_and_stays_available() {
        let mut app = app_with(&["y=1"]);
        type_text(&mut app, "h(p)=p[2,5]");
        let before = screen(&mut app, 100, 30);
        let y = app.layout.list.y + 9;
        assert!(before.row_text(y).contains("+ type an expression"));
        let x = app.layout.list.x + 3;
        click(&mut app, x, y);
        assert_eq!(app.document.expressions.len(), 2);
        assert!(app.input().is_empty());
        let after = screen(&mut app, 100, 30);
        assert!(after.row_text(y - 1).contains("+ type an expression"));
        assert!(text(&after).contains("h(p)=p [2; 5]"));
        assert!(!text(&after).contains("▸ curve"));
    }

    #[test]
    fn a_slider_track_accepts_drag_and_clamps_to_the_endpoints() {
        let mut app = app_with(&["a=0 [-3,3]", "y=ax"]);
        let _ = screen(&mut app, 100, 30);
        let id = app.document.expressions[0].id;
        let bar = crate::chrome::slider_track(app.layout.list, app.document(), 0, 0, false)
            .expect("track");
        click(&mut app, bar.x, bar.y);
        assert_eq!(app.sliders.preview[&id], -3.0);
        app.handle(&Event::Mouse(MouseEvent {
            x: bar.right() + 4,
            y: bar.y,
            kind: MouseKind::Drag,
            mods: Mods::NONE,
        }));
        assert_eq!(app.sliders.preview[&id], 3.0);
        assert!(app.editing().is_none());
    }

    #[test]
    fn keyboard_and_rail_recolour_the_graph_and_its_sliders_without_resampling() {
        let mut app = app_with(&["y=ax+p", "a=1", "p=2"]);
        app.dispatch(Action::NextField);
        let _ = screen(&mut app, 100, 30);
        let builds = app.graph_cache.builds();
        app.dispatch(Action::Insert('c'));
        let frame = screen(&mut app, 100, 30);
        let list = app.layout.list;
        let graph = app.layout.graph;
        let colour = app.theme().series(2);
        for row in [0, 5, 10] {
            assert_eq!(
                frame
                    .get(i32::from(list.x + 1), i32::from(list.y + row))
                    .expect("rail")
                    .fg,
                colour
            );
        }
        assert!(
            (graph.y..graph.bottom()).any(|y| (graph.x..graph.right()).any(|x| {
                frame
                    .get(i32::from(x), i32::from(y))
                    .is_some_and(|cell| cell.fg == colour)
            }))
        );
        assert_eq!(app.graph_cache.builds(), builds);
        click(&mut app, list.x + 1, list.y + 5);
        assert_eq!(app.document.expressions[0].slot, 3);
        assert_eq!(app.selected, 1);
        assert!(app.editing.is_none());
        app.dispatch(Action::Insert('C'));
        assert_eq!(app.document.expressions[0].slot, 2);
        app.dispatch(Action::Undo);
        assert_eq!(app.document.expressions[0].slot, 3);
        app.dispatch(Action::Redo);
        assert_eq!(app.document.expressions[0].slot, 2);
        let saved = eqdraw_core::io::eqd::render(app.document());
        let loaded = eqdraw_core::io::eqd::parse(&saved).expect("document");
        assert_eq!(loaded.document.expressions[0].slot, 2);
    }

    #[test]
    fn shared_slider_targets_the_first_visible_curve_and_wraps_colours() {
        let mut app = app_with(&["a=1", "y=ax", "y=a+x"]);
        app.document.expressions[1].visible = false;
        app.document.expressions[2].slot = 8;
        app.dispatch(Action::NextField);
        app.dispatch(Action::Insert('c'));
        assert_eq!(app.document.expressions[1].slot, 2);
        assert_eq!(app.document.expressions[2].slot, 1);
        app.dispatch(Action::Insert('C'));
        assert_eq!(app.document.expressions[2].slot, 8);
    }

    #[test]
    fn clicking_the_empty_slot_focuses_the_editor() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::NextField);
        assert_eq!(app.focus(), Focus::List);
        let _ = screen(&mut app, 100, 30);
        let layout = Layout::for_size(100, 30);
        click(&mut app, layout.list.x + 2, layout.list.y + 4);
        assert_eq!(app.focus(), Focus::Input);
    }

    #[test]
    fn a_click_selects_a_card_and_a_second_click_edits_it() {
        let mut app = app_with(&["y=sin(x)", "y=x"]);
        let _ = screen(&mut app, 100, 30);
        let layout = Layout::for_size(100, 30);
        let x = layout.list.x + 2;
        let first = layout.list.y;
        click(&mut app, x, first);
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.selected, 0);
        assert_eq!(app.editing, None);

        click(&mut app, x, first + 3);
        assert_eq!(app.selected, 0, "the gap is not clickable");
        click(&mut app, x, first + 5);
        assert_eq!(app.selected, 1);
        assert_eq!(app.editing, None);

        click(&mut app, x, first + 5);
        assert_eq!(app.focus(), Focus::Input);
        assert!(app.editing.is_some());
        assert_eq!(app.input(), "y=x");
    }

    #[test]
    fn clicking_the_empty_slot_starts_a_new_expression() {
        let mut app = app_with(&["y=x"]);
        let _ = screen(&mut app, 100, 30);
        let layout = Layout::for_size(100, 30);
        let x = layout.list.x + 2;
        click(&mut app, x, layout.list.y + 4);
        assert_eq!(app.focus(), Focus::Input);
        assert!(app.editing().is_none());
        assert!(app.input().is_empty());

        type_text(&mut app, "y=2x");
        app.dispatch(Action::Submit);
        assert_eq!(app.document().expressions.len(), 2);
        assert_eq!(
            crate::chrome::card_at(layout.list, app.document(), 1, layout.list.y + 8),
            Some(2)
        );
    }

    #[test]
    fn clicking_the_graph_focuses_it() {
        let mut app = app_with(&["y=sin(x)"]);
        let _ = screen(&mut app, 100, 30);
        let layout = Layout::for_size(100, 30);
        click(&mut app, layout.graph.x + 2, layout.graph.y + 2);
        assert_eq!(app.focus(), Focus::Graph);
    }

    #[test]
    fn clicking_away_commits_the_editor() {
        let mut app = app();
        type_text(&mut app, "y=x");
        let _ = screen(&mut app, 100, 30);
        let layout = Layout::for_size(100, 30);
        click(&mut app, layout.graph.x + 2, layout.graph.y + 2);
        assert_eq!(app.document().expressions.len(), 1);
        assert!(app.input().is_empty());
        assert_eq!(app.focus(), Focus::Graph);
    }

    #[test]
    fn a_click_does_not_escape_the_help_overlay() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::NextField);
        app.dispatch(Action::Help);
        let _ = screen(&mut app, 100, 30);
        let layout = Layout::for_size(100, 30);
        click(&mut app, layout.list.x + 2, layout.list.y + 4);
        assert_eq!(app.focus(), Focus::List);
        assert!(app.overlay_open());
    }

    #[test]
    fn question_mark_opens_help_from_the_input() {
        let mut app = app();
        assert!(!app.overlay_open());
        app.dispatch(Action::Insert('?'));
        assert!(app.overlay_open());
        assert!(app.input().is_empty());
        app.dispatch(Action::Insert('?'));
        assert!(!app.overlay_open());
    }

    #[test]
    fn a_question_mark_inside_an_expression_is_text() {
        let mut app = app();
        type_text(&mut app, "y=1");
        app.dispatch(Action::Insert('?'));
        assert!(!app.overlay_open());
        assert_eq!(app.input(), "y=1?");
    }

    #[test]
    fn space_toggles_the_selected_curve_from_the_list() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::NextField);
        app.dispatch(Action::Insert(' '));
        assert!(!app.document().expressions[0].visible);
        assert!(app.input().is_empty());
        app.dispatch(Action::Insert(' '));
        assert!(app.document().expressions[0].visible);
    }

    #[test]
    fn hiding_a_curve_toggles_visibility() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::NextField);
        assert!(app.document().expressions[0].visible);
        app.dispatch(Action::ToggleVisible);
        assert!(!app.document().expressions[0].visible);
        app.dispatch(Action::Undo);
        assert!(app.document().expressions[0].visible);
    }

    #[test]
    fn zoom_and_pan_change_the_viewport() {
        let mut app = app_with(&["y=sin(x)"]);
        let width = app.document().viewport.width();
        app.dispatch(Action::ZoomIn);
        assert!(app.document().viewport.width() < width);
        let centre = app.document().viewport.x_center();
        app.dispatch(Action::PanRight);
        assert!(app.document().viewport.x_center() > centre);
        app.dispatch(Action::ResetView);
        assert!((app.document().viewport.width() - width).abs() < 1e-9);
    }

    #[test]
    fn cycling_the_theme_updates_the_persisted_setting() {
        let mut app = app();
        assert_eq!(app.theme().flavour(), Flavour::Mocha);
        app.dispatch(Action::CycleTheme);
        assert_eq!(app.theme().flavour(), Flavour::Macchiato);
        assert_eq!(app.document().settings.theme, Flavour::Macchiato);
    }

    #[test]
    fn help_opens_and_closes_with_escape() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::Help);
        assert!(app.overlay_open());
        app.dispatch(Action::Cancel);
        assert!(!app.overlay_open());
    }

    #[test]
    fn escape_leaves_the_input_without_losing_the_draft() {
        let mut app = app();
        type_text(&mut app, "draft");
        app.dispatch(Action::Cancel);
        assert_eq!(app.focus(), Focus::List);
        assert_eq!(app.input(), "draft");
    }

    #[test]
    fn save_dialog_preserves_drafts_and_confirms_overwrites() {
        let mut app = app();
        let directory = std::env::temp_dir().join(format!("eqdraw-save-{}", std::process::id()));
        let base = directory.join("đồ thị");
        let path = base.with_extension("eqd");
        let other = directory.join("other.plot");
        type_text(&mut app, "y=x");
        let _ = screen(&mut app, 80, 24);
        let button = crate::chrome::save_button(app.layout.tabs.expect("tabs")).expect("save");
        click(&mut app, button.x, button.y);
        assert!(text(&screen(&mut app, 80, 24)).contains("save as"));
        type_text(&mut app, "discard");
        app.dispatch(Action::Cancel);
        assert_eq!(app.input(), "y=x");
        assert!(app.path().is_none());
        app.dispatch(Action::Save);
        app.dispatch(Action::Submit);
        assert!(app.overlay_open());
        app.dispatch(Action::Paste(base.display().to_string()));
        let (_, _, save) = crate::chrome::save_layout(app.layout.screen);
        click(&mut app, save.x, save.y);
        assert_eq!(app.path(), Some(path.as_path()));
        assert!(!app.is_dirty() && !app.overlay_open());
        let load =
            |path: &std::path::Path| eqdraw_core::io::load(path).expect("read document").document;
        assert_eq!(load(&path).expressions[0].source, "y=x");
        type_text(&mut app, "// Note");
        app.dispatch(Action::Save);
        assert_eq!(load(&path).expressions.len(), 2);
        std::fs::write(&other, "keep me").expect("existing file");
        app.dispatch(Action::SaveAs);
        app.dispatch(Action::Paste(other.display().to_string()));
        app.dispatch(Action::Submit);
        assert_eq!(std::fs::read_to_string(&other).expect("file"), "keep me");
        assert!(text(&screen(&mut app, 80, 24)).contains("overwrite"));
        app.dispatch(Action::Submit);
        assert_eq!(app.path(), Some(other.as_path()));
        assert_eq!(load(&path), load(&other));
        std::fs::remove_dir_all(directory).expect("cleanup");
    }

    #[test]
    fn a_toast_expires_after_its_lifetime() {
        let mut app = app();
        app.notify("saved", super::ToastKind::Success);
        assert!(app.toast_text().is_some());
        app.toast.as_mut().expect("toast").born -= TOAST_LIFETIME;
        app.tick(Instant::now());
        assert!(app.toast_text().is_none());
    }

    #[test]
    fn the_screen_renders_at_every_breakpoint() {
        let mut app = app_with(&["y=sin(x)", "a = 1.0", "y=cos("]);
        for (width, height) in [(120, 40), (80, 30), (50, 12), (30, 10)] {
            let surface = screen(&mut app, width, height);
            let body = text(&surface);
            assert!(body.contains("sin(x)"), "{width}x{height}:\n{body}");
        }
    }

    #[test]
    fn the_help_overlay_is_drawn_over_the_graph() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::Help);
        let body = text(&screen(&mut app, 100, 34));
        assert!(body.contains("help"));
        assert!(body.contains("ctrl+q"));
        assert!(body.contains("[ / ]              slower / faster"));
        assert!(body.contains("m                  playback mode"));
        assert!(!body.contains("slider range"));
        assert!(
            !body
                .chars()
                .any(|ch| matches!(ch, '╔' | '╗' | '╚' | '╝' | '═' | '║')),
            "the overlay must be flat, not outlined:\n{body}"
        );
    }

    #[test]
    fn the_ascii_screen_is_pure_ascii() {
        let mut app = App::new(
            {
                let mut document = Document::new("test");
                document.add("y=sin(x)");
                document
            },
            Theme::new(Flavour::Mocha, ColorDepth::Truecolor),
            true,
            WidthMode::Auto,
        );
        app.dispatch(Action::Help);
        let surface = screen(&mut app, 80, 30);
        assert!(text(&surface).is_ascii());
    }

    #[test]
    fn the_screen_never_draws_line_glyphs() {
        let mut app = app_with(&["y=sin(x)", "y=x^2/8-3"]);
        for (width, height) in [(120, 40), (80, 30), (60, 24)] {
            let surface = screen(&mut app, width, height);
            let layout = Layout::for_size(width, height);
            for area in [
                layout.list,
                layout.tabs.unwrap_or(crate::layout::Rect::EMPTY),
                layout.hint.unwrap_or(crate::layout::Rect::EMPTY),
            ] {
                assert!(
                    line_glyph_in(&surface, area, Some(layout.list.x + 1)).is_none(),
                    "line glyph in the chrome at {width}x{height}: {area:?}"
                );
            }
        }
    }

    #[test]
    fn overlays_never_draw_line_glyphs() {
        let mut app = app_with(&["y=sin(x)"]);
        app.dispatch(Action::ToggleVisible);
        let surface = screen(&mut app, 100, 34);
        let body = text(&surface);
        assert!(body.contains("curve hidden"), "toast missing:\n{body}");
        let toast = Layout::for_size(100, 34).toast_area();
        assert!(
            line_glyph_in(&surface, toast, None).is_none(),
            "toast used a line glyph:\n{body}"
        );

        app.dispatch(Action::Help);
        let surface = screen(&mut app, 100, 34);
        let body = text(&surface);
        assert!(body.contains("ctrl+q"), "help missing:\n{body}");
        let interior = crate::layout::Rect::new(20, 8, 60, 17);
        assert!(
            line_glyph_in(&surface, interior, None).is_none(),
            "help used a line glyph:\n{body}"
        );
    }

    #[test]
    fn quitting_is_explicit() {
        let mut app = app();
        assert!(!app.should_quit());
        app.dispatch(Action::Quit);
        assert!(app.should_quit());
    }

    #[test]
    fn unsaved_changes_need_a_second_ctrl_q() {
        let mut app = app();
        type_text(&mut app, "y=x");
        app.dispatch(Action::Submit);
        assert!(app.is_dirty());
        app.dispatch(Action::Quit);
        assert!(!app.should_quit());
        assert!(app.toast_text().is_some_and(|text| text.contains("ctrl+q")));
        app.dispatch(Action::Quit);
        assert!(app.should_quit());
    }

    #[test]
    fn a_clean_document_quits_immediately() {
        let mut app = app();
        app.dispatch(Action::Quit);
        assert!(app.should_quit());
    }

    #[test]
    fn the_theme_keeps_the_series_palette_in_sync() {
        let mut app = app_with(&["y=sin(x)"]);
        let surface = screen(&mut app, 60, 20);
        let expected = app.theme().series(1);
        let found = (0..surface.rows()).any(|row| {
            (0..surface.cols()).any(|col| {
                surface
                    .get(i32::from(col), i32::from(row))
                    .is_some_and(|cell| cell.fg == expected)
            })
        });
        assert!(found, "graph did not use the series colour");
        assert_ne!(app.theme().series(1), app.theme().get(Token::Fg));
    }
}
