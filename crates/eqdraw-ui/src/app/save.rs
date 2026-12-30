use super::{Action, App, Focus, Overlay, PathBuf, ToastKind};
use eqdraw_core::io;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct SaveDialog {
    pub(super) name: String,
    pub(super) caret: usize,
    pub(super) message: Option<String>,
    pub(super) overwrite: bool,
    pub(super) resume_settings: Option<super::settings::Menu>,
}

impl SaveDialog {
    fn edit(&mut self, action: Action) {
        let prev = self.name[..self.caret]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
        let next = self.name[self.caret..]
            .chars()
            .next()
            .map_or(self.caret, |ch| self.caret + ch.len_utf8());
        match action {
            Action::Left => self.caret = prev,
            Action::Right => self.caret = next,
            Action::Home => self.caret = 0,
            Action::End => self.caret = self.name.len(),
            Action::Backspace => {
                self.name.replace_range(prev..self.caret, "");
                self.caret = prev;
            }
            Action::Delete => self.name.replace_range(self.caret..next, ""),
            Action::Insert(ch) if !ch.is_control() && self.name.len() + ch.len_utf8() <= 4096 => {
                self.name.insert(self.caret, ch);
                self.caret += ch.len_utf8();
            }
            Action::Paste(text) => {
                let text = text.trim_end_matches(['\r', '\n']);
                if text.chars().any(char::is_control) || self.name.len() + text.len() > 4096 {
                    self.message = Some("invalid path".into());
                    self.overwrite = false;
                    return;
                }
                self.name.insert_str(self.caret, text);
                self.caret += text.len();
            }
            _ => return,
        }
        self.overwrite = false;
        self.message = None;
    }

    fn target(&mut self) -> Option<PathBuf> {
        let name = self.name.trim();
        let mut path = PathBuf::from(name);
        if path.file_name().is_none()
            || name.ends_with(std::path::is_separator)
            || path.is_dir()
            || name.chars().any(char::is_control)
        {
            self.message = Some("enter a file name".into());
            return None;
        }
        path.set_extension("eqd");
        if path.exists() && !self.overwrite {
            self.overwrite = true;
            self.message = Some("file exists: overwrite?".into());
            return None;
        }
        Some(path)
    }
}

impl App {
    pub(super) fn save(&mut self, save_as: bool) {
        if !save_as && let Some(path) = self.path.clone() {
            if path.extension().is_some_and(|ext| ext == "eqd") {
                self.write_document(path);
            } else {
                let name = path.with_extension("eqd").to_string_lossy().into_owned();
                self.overlay = Overlay::Save(SaveDialog {
                    caret: name.len(),
                    name,
                    ..SaveDialog::default()
                });
            }
            return;
        }
        self.dragging = None;
        self.toast = None;
        self.overlay = Overlay::Save(SaveDialog::default());
    }

    pub(super) fn save_action(&mut self, action: Action) {
        let Overlay::Save(dialog) = &mut self.overlay else {
            return;
        };
        match action {
            Action::Cancel => self.close_save_dialog(),
            Action::Quit => self.overlay = Overlay::None,
            Action::Submit | Action::Save => {
                if let Some(path) = dialog.target() {
                    self.write_document(path);
                }
            }
            Action::PasteClipboard => dialog.edit(Action::Paste(self.clipboard.clone())),
            other => dialog.edit(other),
        }
    }

    fn close_save_dialog(&mut self) {
        if let Overlay::Save(dialog) = std::mem::take(&mut self.overlay)
            && let Some(menu) = dialog.resume_settings
        {
            self.overlay = Overlay::Settings(menu);
        }
    }

    fn write_document(&mut self, path: PathBuf) {
        if !self.input.trim().is_empty() {
            self.focus = Focus::Input;
            self.submit();
            if !self.input.trim().is_empty() {
                self.close_save_dialog();
                return;
            }
        }
        let old_title = if self.document.title == "Untitled graph" {
            path.file_stem()
                .and_then(|s| s.to_str())
                .map(|stem| std::mem::replace(&mut self.document.title, stem.to_owned()))
        } else {
            None
        };
        match io::save(&self.document, &path) {
            Ok(()) => {
                self.dirty = false;
                self.close_save_dialog();
                self.notify(format!("saved {}", path.display()), ToastKind::Success);
                self.path = Some(path);
            }
            Err(error) => {
                if let Some(title) = old_title {
                    self.document.title = title;
                }
                let message = format!("save failed: {error}");
                if let Overlay::Save(dialog) = &mut self.overlay {
                    dialog.message = Some(message);
                    dialog.overwrite = false;
                } else {
                    self.notify(message, ToastKind::Error);
                }
            }
        }
    }
}
