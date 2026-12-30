use super::{Action, App, Flavour, Overlay, Painter, PathBuf, Rect, ToastKind, Token};
use crate::chrome::{Dialog, accent};
use crate::config::ColorTheme;
use crate::widgets::Align;
use eqdraw_core::model::{AngleMode, Coordinates, Settings};
use eqdraw_term::cell::Attrs;

#[derive(Clone, Copy, Debug)]
enum Field {
    Coordinates,
    Angle,
    Grid,
    Axes,
    Labels,
    Theme,
}

const FIELDS: [Field; 5] = [
    Field::Coordinates,
    Field::Angle,
    Field::Grid,
    Field::Axes,
    Field::Labels,
];

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Coordinates => "Coordinates",
            Self::Angle => "Angle",
            Self::Grid => "Grid",
            Self::Axes => "Axes",
            Self::Labels => "Labels",
            Self::Theme => "Theme",
        }
    }

    fn group(self) -> &'static str {
        match self {
            Self::Coordinates | Self::Angle => "Graph",
            Self::Grid | Self::Axes | Self::Labels => "Display",
            Self::Theme => "Appearance",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Coordinates => "Coordinate system for this graph.",
            Self::Angle => "Angle unit for trigonometric functions.",
            Self::Grid => "Show lines, dots, or no grid.",
            Self::Axes => "Show the coordinate axes.",
            Self::Labels => "Show labels on the axes.",
            Self::Theme => "Color theme used across the interface.",
        }
    }

    fn value(self, s: &Settings, config: ColorTheme) -> &'static str {
        let toggle = |on| if on { "on" } else { "off" };
        match self {
            Self::Coordinates => s.coordinates.as_str(),
            Self::Angle => s.angle.as_str(),
            Self::Grid => s.grid.as_str(),
            Self::Axes => toggle(s.axes),
            Self::Labels => toggle(s.labels),
            Self::Theme => config.as_str(),
        }
    }

    fn change(self, s: &mut Settings, backward: bool) {
        match self {
            Self::Coordinates => {
                s.coordinates = match s.coordinates {
                    Coordinates::Cartesian => Coordinates::Polar,
                    Coordinates::Polar => Coordinates::Cartesian,
                }
            }
            Self::Angle => {
                s.angle = match s.angle {
                    AngleMode::Degrees => AngleMode::Radians,
                    AngleMode::Radians => AngleMode::Degrees,
                }
            }
            Self::Grid => s.grid = s.grid.cycle(backward),
            Self::Axes => s.axes = !s.axes,
            Self::Labels => s.labels = !s.labels,
            Self::Theme => {}
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Menu {
    original: Settings,
    graph: Settings,
    config_saved: ColorTheme,
    config: ColorTheme,
    session_theme: Flavour,
    config_tab: bool,
    config_error: Option<String>,
    selected: usize,
    error: Option<String>,
}

#[derive(Clone, Copy)]
enum Row {
    Gap,
    Group(&'static str),
    Field(usize, Field),
}

impl Menu {
    fn fields(&self) -> &'static [Field] {
        if self.config_tab {
            &[Field::Theme]
        } else {
            &FIELDS
        }
    }

    fn layout(&self, screen: Rect) -> (Dialog, Vec<(u16, Row)>) {
        let graph = Dialog::new(screen, 18);
        let dialog = if self.config_tab && graph.area.height > 11 {
            Dialog::new(Rect::new(screen.x, graph.area.y, screen.width, 11), 11)
        } else {
            graph
        };
        let top = dialog.body_y() + if dialog.area.height >= 10 { 2 } else { 1 };
        let end = dialog
            .primary
            .y
            .saturating_sub(if dialog.area.height >= 9 { 2 } else { 1 });
        let slots = usize::from(end.saturating_sub(top));
        let fields = self.fields();
        let mut rows = Vec::new();
        let mut previous = None;
        for (index, field) in fields.iter().copied().enumerate() {
            if previous != Some(field.group()) {
                if previous.is_some() {
                    rows.push(Row::Gap);
                }
                rows.push(Row::Group(field.group()));
                previous = Some(field.group());
            }
            rows.push(Row::Field(index, field));
        }
        if rows.len() > slots {
            let start = (self.selected + 1).saturating_sub(slots);
            rows = fields
                .iter()
                .copied()
                .enumerate()
                .skip(start)
                .take(slots)
                .map(|(index, field)| Row::Field(index, field))
                .collect();
        }
        (dialog, (top..end).zip(rows).collect())
    }

    fn tabs(dialog: Dialog) -> [Rect; 2] {
        let row = dialog.row(dialog.body_y());
        let left = row.width.saturating_sub(1) / 2;
        let right = row.width.saturating_sub(left + 1);
        [
            row.take_cols(left),
            Rect::new(row.x + left + 1, row.y, right, 1),
        ]
    }

    pub(super) fn draw(&self, painter: &mut Painter<'_>, screen: Rect) {
        let (dialog, rows) = self.layout(screen);
        let area = dialog.area;
        if area.width < 20 || area.height < 6 {
            return;
        }
        let muted = painter.style(Token::FgMuted, Token::BgPanel);
        dialog.panel(painter, "settings");
        let tabs = Self::tabs(dialog);
        let graph_tab = if self.graph == self.original {
            ".eqd"
        } else {
            ".eqd *"
        };
        let config_tab = if self.config == self.config_saved {
            "config"
        } else {
            "config *"
        };
        for (index, label) in [graph_tab, config_tab].into_iter().enumerate() {
            let active = self.config_tab == (index == 1);
            let bg = if active {
                Token::BgElevated
            } else {
                Token::BgWell
            };
            let style = if active {
                accent(painter, Token::AccentInfo, bg, Attrs::BOLD)
            } else {
                painter.style(Token::FgMuted, bg)
            };
            painter.fill(tabs[index], bg);
            painter.line(tabs[index], label, style, Align::Centre);
        }
        for (y, row) in rows {
            let inner = dialog.row(y);
            let (index, field) = match row {
                Row::Gap => continue,
                Row::Group(title) => {
                    painter.line(inner, title, muted.with_attrs(Attrs::BOLD), Align::Left);
                    continue;
                }
                Row::Field(index, field) => (index, field),
            };
            let label = if area.width < 26 && matches!(field, Field::Coordinates) {
                "Coords"
            } else {
                field.label()
            };
            let value = field.value(&self.graph, self.config);
            let active = self.selected == index;
            let bg = if active {
                Token::BgElevated
            } else {
                Token::BgPanel
            };
            if active {
                painter.fill(Rect::new(area.x, y, area.width, 1), bg);
                painter.put(
                    i32::from(area.x),
                    i32::from(y),
                    '▏',
                    accent(painter, Token::AccentInfo, bg, Attrs::NONE),
                );
            }
            let wide = inner.width >= 28;
            let right = inner.right() - if wide { 2 } else { 0 };
            let value_start = right - value.len() as u16;
            let label_width = value_start.saturating_sub(inner.x + if wide { 3 } else { 1 });
            let text = painter.style(Token::Fg, bg);
            painter.line(inner.take_cols(label_width), label, text, Align::Left);
            painter.line(
                Rect::new(value_start, y, value.len() as u16, 1),
                value,
                if active { text } else { muted },
                Align::Left,
            );
            if active && wide {
                painter.put(i32::from(value_start - 2), i32::from(y), '‹', text);
                painter.put(i32::from(inner.right() - 1), i32::from(y), '›', text);
            }
        }
        let error = if self.config_tab {
            self.error.as_deref().or(self.config_error.as_deref())
        } else {
            self.error.as_deref()
        };
        let tip = self.fields()[self.selected].description();
        if area.height >= 9 || error.is_some() {
            painter.line(
                dialog.row(dialog.primary.y - 2),
                error.unwrap_or(tip),
                if error.is_some() {
                    accent(painter, Token::Error, Token::BgPanel, Attrs::BOLD)
                } else {
                    muted
                },
                Align::Left,
            );
        }
        dialog.primary_action(
            painter,
            if self.config_tab {
                "↵ save"
            } else {
                "↵ apply"
            },
            Token::AccentInfo,
        );
    }
}

impl App {
    pub fn configure_settings(
        &mut self,
        path: Option<PathBuf>,
        auto: Flavour,
        warning: Option<String>,
    ) {
        self.config_path = path;
        self.auto_theme = auto;
        if let Some(message) = warning {
            self.notify(message, ToastKind::Warning);
        }
    }

    pub(super) fn open_settings(&mut self) {
        self.dragging = None;
        let (config, config_error) =
            match self.config_path.as_deref().map(crate::config::read_theme) {
                Some(Ok(theme)) => (theme, None),
                Some(Err(error)) => (ColorTheme::Auto, Some(format!("settings.json: {error}"))),
                None => (ColorTheme::Auto, Some("no config directory".into())),
            };
        self.overlay = Overlay::Settings(Menu {
            original: self.document.settings,
            graph: self.document.settings,
            config_saved: config,
            config,
            session_theme: self.theme.flavour(),
            config_tab: false,
            config_error,
            selected: 0,
            error: None,
        });
    }

    pub(super) fn settings_click(&mut self, x: u16, y: u16) {
        let Overlay::Settings(menu) = &mut self.overlay else {
            return;
        };
        let (dialog, rows) = menu.layout(self.layout.screen);
        if !dialog.area.contains(x, y) {
            return;
        }
        if let Some(index) = Menu::tabs(dialog).iter().position(|tab| tab.contains(x, y)) {
            if menu.config_tab != (index == 1) {
                self.settings_action(Action::NextField);
            }
            return;
        }
        let action = if dialog.close.contains(x, y) {
            Action::Cancel
        } else if dialog.primary.contains(x, y) {
            Action::Submit
        } else if let Some(index) = rows.into_iter().find_map(|(row, item)| match item {
            Row::Field(index, _) if row == y => Some(index),
            _ => None,
        }) {
            menu.selected = index;
            if x < dialog.area.x + dialog.area.width / 2 {
                Action::Left
            } else {
                Action::Right
            }
        } else {
            return;
        };
        self.settings_action(action);
    }

    pub(super) fn settings_action(&mut self, action: Action) {
        let Overlay::Settings(menu) = &mut self.overlay else {
            return;
        };
        let n = menu.fields().len();
        match action {
            Action::NextField | Action::PreviousField => {
                menu.config_tab = !menu.config_tab;
                menu.selected = 0;
                menu.error = None;
                if menu.config_tab {
                    self.document.settings = menu.original;
                    let preview = if menu.config == menu.config_saved {
                        menu.session_theme
                    } else {
                        menu.config.resolve(self.auto_theme)
                    };
                    self.theme = self.theme.with_flavour(preview);
                } else {
                    self.document.settings = menu.graph;
                    self.theme = self.theme.with_flavour(menu.session_theme);
                }
            }
            Action::SelectPrevious => menu.selected = (menu.selected + n - 1) % n,
            Action::SelectNext => menu.selected = (menu.selected + 1) % n,
            Action::Left | Action::Right | Action::Insert(' ') => {
                let field = menu.fields()[menu.selected];
                menu.error = None;
                if menu.config_tab {
                    if menu.config_error.is_some() {
                        return;
                    }
                    menu.config = menu.config.cycle(action == Action::Left);
                    self.theme = self
                        .theme
                        .with_flavour(menu.config.resolve(self.auto_theme));
                } else {
                    field.change(&mut menu.graph, action == Action::Left);
                    self.document.settings = menu.graph;
                }
            }
            Action::Cancel | Action::Settings | Action::Quit => {
                self.document.settings = menu.original;
                self.theme = self.theme.with_flavour(menu.session_theme);
                self.overlay = Overlay::None;
                if action == Action::Quit {
                    self.request_quit();
                }
            }
            Action::Submit | Action::Save if menu.config_tab => {
                if menu.config_error.is_some() {
                    return;
                }
                let Some(path) = &self.config_path else {
                    return;
                };
                if let Err(error) = crate::config::save(path, menu.config) {
                    menu.error = Some(format!("settings.json: {error}"));
                    return;
                }
                menu.config_saved = menu.config;
                menu.session_theme = menu.config.resolve(self.auto_theme);
                self.theme = self.theme.with_flavour(menu.session_theme);
                if menu.graph == menu.original {
                    self.overlay = Overlay::None;
                }
                self.notify("theme saved to settings.json", ToastKind::Success);
            }
            Action::Submit | Action::Save => {
                let Overlay::Settings(mut menu) = std::mem::take(&mut self.overlay) else {
                    return;
                };
                self.document.settings = menu.original;
                self.edit_document(|doc| doc.settings = menu.graph);
                menu.original = menu.graph;
                if action == Action::Save {
                    self.save(false);
                } else {
                    self.notify("settings applied", ToastKind::Success);
                }
                if menu.config != menu.config_saved {
                    if let Overlay::Save(dialog) = &mut self.overlay {
                        dialog.resume_settings = Some(menu);
                    } else {
                        self.overlay = Overlay::Settings(menu);
                    }
                }
            }
            _ => {}
        }
    }
}
