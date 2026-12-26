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
    Textures(PathBuf),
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
    pub fn accepts_drop(&self) -> bool {
        !self.confirm
            && self.picker.is_none()
            && (self.list.in_list()
                || matches!(self.list.title(), i18n::MOD_MANAGE | i18n::MOD_BROWSE))
    }
    pub fn import(&mut self, root: &Path, path: PathBuf) -> Result<()> {
        self.list.import_file(root, path).map(drop)
    }
    fn textures(&self, path: PathBuf) -> Result<Step> {
        if self.list.changed() {
            return Err("Apply or discard pending mod edits before importing textures.".into());
        }
        Ok(Step::Textures(path))
    }
    pub fn poll(&mut self, root: &Path, row: &mut usize) -> Option<Result<Step>> {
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
                    self.import(root, path).map(|()| Step::Stay)
                }
                Ok(None) => Ok(Step::Stay),
                Err(e) => Err(e.into()),
            });
        }
        let result = self.list.poll_file()?;
        *row = 0;
        Some(result.and_then(|action| match action {
            PackageAction::Focus(i) => {
                *row = i;
                Ok(Step::Stay)
            }
            PackageAction::Other(path) => self.textures(path),
            _ => Err("Unsupported add-on".into()),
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
            PackageAction::Other(path) => return self.textures(path),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs::File,
        io::Write,
        time::{Duration, Instant},
    };

    fn inspect(manager: &mut Manager, root: &Path, path: &Path) -> Result<Step> {
        manager.import(root, path.into())?;
        assert!(!manager.accepts_drop());
        let start = Instant::now();
        loop {
            if let Some(step) = manager.poll(root, &mut 0) {
                if manager.title() != i18n::READING {
                    return step;
                }
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn texture_handoff_preserves_pending_mod_edits_and_confirmation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let options = crate::Options {
            data: Some(root.into()),
            ..Default::default()
        };
        let active = Active::load(Options::new(&options, root, root, None)?, false)?;
        let mut manager = Manager::new(&active);
        let path = root.join("example.ZIP");
        let mut zip = zip::ZipWriter::new(File::create(&path)?);
        zip.start_file("mod.toml", zip::write::SimpleFileOptions::default())?;
        zip.write_all(include_bytes!("../../../examples/load-prompt/mod.toml"))?;
        zip.finish()?;
        assert!(matches!(inspect(&mut manager, root, &path)?, Step::Stay));
        assert_eq!(manager.title(), i18n::MOD_REVIEW);
        assert!(!manager.accepts_drop());
        manager.command(&mut 1, root, false, true)?;
        assert!(manager.accepts_drop());
        assert!(inspect(&mut manager, root, root).is_err());
        assert!(manager.list.changed());
        manager.command(&mut 0, root, true, false)?;
        manager.command(&mut 0, root, false, true)?;
        assert!(!manager.accepts_drop());
        assert_eq!(manager.title(), i18n::APPLY_AND_RESTART);
        manager.reset();
        assert!(matches!(inspect(&mut manager, root, root)?, Step::Textures(p) if p == root));
        assert!(!root.join("mods/installed.toml").exists());
        Ok(())
    }
}
