//! Mido owns the staged edits. An explicit confirmation is required before
//! publishing a whole load order and leaving the running game.
use super::{language::Language, Line, Result};
use crate::packages::{Active, Options, PackageAction, Selection};
use mido::i18n;
use std::{
    path::{Path, PathBuf},
    sync::mpsc,
};

type Pick = std::result::Result<Option<PathBuf>, String>;
pub(super) struct Manager {
    options: Options,
    list: Selection,
    picker: Option<mpsc::Receiver<Pick>>,
    confirm: bool,
}
pub(super) enum Step {
    Stay,
    Back,
    Restart,
}
impl Manager {
    pub fn new(active: &Active) -> Self {
        Self {
            options: active.options.clone(),
            list: active.selection.clone(),
            picker: None,
            confirm: false,
        }
    }
    pub fn summary(&self) -> String {
        self.list.summary()
    }
    pub fn title(&self) -> &'static str {
        if self.confirm {
            i18n::APPLY_AND_RESTART
        } else {
            self.list.title()
        }
    }
    pub fn rows(&self, lang: &Language) -> Vec<Line> {
        if self.confirm {
            return [i18n::CANCEL, i18n::APPLY_AND_RESTART]
                .into_iter()
                .map(|s| Line::Setting(lang.text(s), String::new(), false))
                .collect();
        }
        self.list
            .rows()
            .into_iter()
            .map(|(k, v)| Line::Setting(lang.path(&k), lang.text(&v), false))
            .collect()
    }
    pub fn hint(&self, row: usize, lang: &Language) -> String {
        if self.confirm {
            return lang.text(i18n::UNSAVED_PROGRESS_WILL_BE_LOST);
        }
        if let Some((id, v)) = self.list.review() {
            return format!(
                "{id}   {}   {}",
                lang.text(&v),
                lang.text(self.list.hint(row))
            );
        }
        if self.list.in_list() && !self.list.changed() {
            if let Some(e) = self.list.failure() {
                return format!("{}  {}", lang.text(i18n::SKIPPED), lang.text(e));
            }
        }
        lang.text(self.list.hint(row))
    }
    pub fn error(&self, note: &str, lang: &Language) -> String {
        let error = lang.text(note);
        self.list.retry_hint(note).map_or(error.clone(), |help| {
            format!("{}   {}", error, lang.text(help))
        })
    }
    fn picker(&mut self) -> Result<()> {
        use sdl3::dialog::{self, DialogError, DialogFileFilter};
        let (tx, rx) = mpsc::channel();
        dialog::show_open_file_dialog(
            &[DialogFileFilter {
                name: "Mido mod package",
                pattern: "zip",
            }],
            None::<PathBuf>,
            false,
            None,
            Box::new(move |result, _| {
                let _ = tx.send(match result {
                    Ok(files) => Ok(files.into_iter().find(|p| !p.as_os_str().is_empty())),
                    Err(DialogError::Canceled) => Ok(None),
                    Err(e) => Err(e.to_string()),
                });
            }),
        )
        .map_err(|e| e.to_string())?;
        self.picker = Some(rx);
        Ok(())
    }
    pub fn poll(&mut self, root: &Path, row: &mut usize) -> Option<Result<()>> {
        if let Some(rx) = &self.picker {
            let result = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(_) => Err("File dialog closed unexpectedly".into()),
                Ok(v) => v,
            };
            self.picker = None;
            return Some(match result {
                Ok(Some(path)) => {
                    *row = 0;
                    self.list.import_file(root, path).map(drop)
                }
                Ok(None) => Ok(()),
                Err(e) => Err(e.into()),
            });
        }
        let result = self.list.poll_file()?;
        *row = 0;
        Some(result.and_then(|action| match action {
            PackageAction::Focus(i) => {
                *row = i;
                Ok(())
            }
            _ => Err("Use a ZIP containing mod.toml. Install textures in Texture packs.".into()),
        }))
    }
    pub fn command(
        &mut self,
        row: &mut usize,
        root: &Path,
        back: bool,
        accept: bool,
    ) -> Result<Step> {
        if self.picker.is_some() {
            return Ok(Step::Stay);
        }
        if self.confirm {
            if back || accept {
                let apply = !back && *row == 1;
                *row = 0;
                self.confirm = false;
                if apply {
                    self.list.apply(&self.options)?.finish()?;
                    return Ok(Step::Restart);
                }
            }
            return Ok(Step::Stay);
        }
        match self.list.command(root, *row, back, accept)? {
            PackageAction::Focus(i) => *row = i,
            PackageAction::Apply => {
                self.confirm = true;
                *row = 0;
            }
            PackageAction::Picker => self.picker()?,
            PackageAction::Back => {
                self.reset();
                return Ok(Step::Back);
            }
            PackageAction::Other(path) => {
                return Err(format!("Not an API 1 mod ZIP: {}", path.display()).into())
            }
            PackageAction::Extra(()) => return Err("Unsupported add-on".into()),
        }
        Ok(Step::Stay)
    }
    pub fn reset(&mut self) {
        self.list.reset();
        self.picker = None;
        self.confirm = false;
    }
}
