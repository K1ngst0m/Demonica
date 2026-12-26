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
    languages: Vec<String>,
    active_text: String,
    choosing_text: bool,
    pending_text: Option<String>,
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
            languages: active.languages.clone(),
            active_text: active.locale.clone().unwrap_or_else(|| "original".into()),
            choosing_text: false,
            pending_text: None,
        }
    }
    fn show_text(&self) -> bool {
        self.list.in_list()
            && (!self.languages.is_empty()
                || (self.options.text_locale != "auto" && self.list.editable()))
    }
    fn choices(&self) -> impl Iterator<Item = &str> {
        ["auto", "original"]
            .into_iter()
            .chain(self.languages.iter().map(String::as_str))
    }
    fn text_label(lang: &Language, code: &str) -> String {
        match code {
            "auto" => lang.text(i18n::AUTO),
            "original" => lang.text("Original English"),
            _ => lang.text(&i18n::language(code)),
        }
    }
    pub fn summary(&self) -> String {
        self.list.summary()
    }
    pub fn title(&self) -> &'static str {
        if self.choosing_text {
            "Game text"
        } else if self.confirm {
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
        if self.choosing_text {
            return self
                .choices()
                .map(|code| {
                    let pending = self.pending_text.as_deref() == Some(code);
                    let state = if pending {
                        lang.text(i18n::PENDING)
                    } else if code == self.options.text_locale {
                        lang.text(i18n::MOD_NOW)
                    } else {
                        String::new()
                    };
                    Line::Setting(Self::text_label(lang, code), state, pending)
                })
                .collect();
        }
        let mut rows: Vec<_> = self
            .list
            .rows()
            .into_iter()
            .map(|(k, v)| Line::Setting(lang.path(&k), lang.text(&v), false))
            .collect();
        if self.show_text() {
            if self.pending_text.is_some() {
                rows[0] = Line::Setting(
                    lang.text(i18n::APPLY_AND_RESTART),
                    lang.text(i18n::PENDING),
                    true,
                );
            }
            rows.push(Line::Setting(
                lang.text("Game text"),
                Self::text_label(
                    lang,
                    self.pending_text.as_ref().unwrap_or(&self.active_text),
                ),
                self.pending_text.is_some(),
            ));
        }
        rows
    }
    pub fn hint(&self, row: usize, lang: &Language) -> String {
        if self.confirm {
            return lang.text(i18n::UNSAVED_PROGRESS_WILL_BE_LOST);
        }
        if self.choosing_text {
            return lang.text("Auto follows the first enabled translation in the load order.");
        }
        if self.show_text() && row == self.list.rows().len() {
            return lang
                .text("Choose a translation or the original English text. Apply to restart.");
        }
        if self.list.in_list() && self.pending_text.is_some() {
            return format!(
                "{}   {}",
                lang.text(i18n::MOD_NOW),
                Self::text_label(lang, &self.active_text)
            );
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
            && !self.choosing_text
            && self.picker.is_none()
            && (self.list.in_list()
                || matches!(self.list.title(), i18n::MOD_MANAGE | i18n::MOD_BROWSE))
    }
    pub fn import(&mut self, root: &Path, path: PathBuf) -> Result<()> {
        self.list.import_file(root, path).map(drop)
    }
    fn textures(&self, path: PathBuf) -> Result<Step> {
        if self.list.changed() || self.pending_text.is_some() {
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
                    if let Some(code) = &self.pending_text {
                        let mut next = self.options.clone();
                        next.text_locale = code.clone();
                        let mut batch = self.list.apply(&next)?;
                        crate::settings::stage_text_locale(
                            root,
                            &self.options.text_locale,
                            code,
                            &mut batch,
                        )?;
                        batch.finish()?;
                    } else {
                        self.list.apply(&self.options)?.finish()?;
                    }
                    return Ok(Step::Restart);
                }
            }
            return Ok(Step::Stay);
        }
        if self.choosing_text {
            if back {
                self.choosing_text = false;
                *row = self.list.rows().len();
            } else if accept {
                let code = self
                    .choices()
                    .nth(*row)
                    .ok_or("Invalid language")?
                    .to_owned();
                self.pending_text = (code != self.options.text_locale).then_some(code);
                self.choosing_text = false;
                *row = 0;
            }
            return Ok(Step::Stay);
        }
        if self.show_text() && accept && *row == self.list.rows().len() {
            self.choosing_text = true;
            let selected = self
                .pending_text
                .as_ref()
                .unwrap_or(&self.options.text_locale);
            *row = self
                .choices()
                .position(|code| code == selected)
                .unwrap_or(1);
            return Ok(Step::Stay);
        }
        if self.list.in_list() && accept && *row == 0 && self.pending_text.is_some() {
            self.confirm = true;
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
        self.choosing_text = false;
        self.pending_text = None;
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
    #[ignore = "requires the US Redux image"]
    fn language_packs_share_a_bank_and_only_the_selected_one_loads() -> Result<()> {
        use mido::mods::transaction::Batch;
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let rom = PathBuf::from(std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux")?);
        let opts = crate::Options {
            data: Some(root.into()),
            ..Default::default()
        };
        let options = || Options::new(&opts, &rom, root, None);
        let bank = "SaveLoad/SaveLoadMess.mbm";
        let title = zakuro_fs::Title::load(&rom)?;
        let original = mido::mods::original(&title, bank)?;
        let install = |id: &str, version: u8, body: &[u8]| -> Result<()> {
            let path = root.join(format!("{id}.zip"));
            let mut zip = zip::ZipWriter::new(File::create(&path)?);
            let spec = zip::write::SimpleFileOptions::default();
            zip.start_file("mod.toml", spec)?;
            writeln!(zip, "api=1\nid={id:?}\nversion=\"{version}\"\ncode_sha256={:?}\n[language]\nlocale={id:?}\ndirectory=\"romfs\"", crate::redux::CODE)?;
            zip.start_file(format!("romfs/{bank}"), spec)?;
            zip.write_all(body)?;
            zip.finish()?;
            let mut batch = Batch::new(root);
            options()?.install(&path, &mut batch)?;
            batch.finish()?;
            Ok(())
        };
        install("es", 1, original)?;
        install("fr", 1, original)?;
        let active = Active::load(options()?, false)?;
        assert_eq!(active.languages, ["es", "fr"]);
        assert_eq!(active.locale.as_deref(), Some("es"));
        let mut manager = Manager::new(&active);
        let mut row = manager.list.rows().len();
        manager.command(&mut row, root, false, true)?;
        assert_eq!(manager.title(), "Game text");
        assert_eq!(manager.choices().nth(3), Some("fr"));
        manager.command(&mut 3, root, false, true)?;
        manager.command(&mut 0, root, false, true)?;
        assert_eq!(options()?.text_locale, "auto");
        assert!(matches!(
            manager.command(&mut 1, root, false, true)?,
            Step::Restart
        ));
        let catalog = root.join("mods/installed.toml");
        let good = std::fs::read(&catalog)?;
        assert!(install("es", 2, &original[..32]).is_err());
        assert_eq!(std::fs::read(&catalog)?, good);
        let active = Active::load(options()?, false)?;
        assert_eq!(active.locale.as_deref(), Some("fr"));
        let mut manager = Manager::new(&active);
        manager.command(&mut 1, root, false, true)?; // Disable Spanish.
        let mut row = manager.list.rows().len();
        manager.command(&mut row, root, false, true)?;
        manager.command(&mut 2, root, false, true)?; // Choose Spanish anyway.
        manager.command(&mut 0, root, false, true)?;
        assert!(manager.command(&mut 1, root, false, true).is_err());
        let unchanged = Active::load(options()?, false)?;
        assert_eq!(unchanged.locale.as_deref(), Some("fr"));
        assert_eq!(unchanged.languages, ["es", "fr"]);
        let mut off = options()?;
        off.text_locale = "original".into();
        let active = Active::load(off, false)?;
        assert!(active.locale.is_none() && active.donor.is_none());
        assert_eq!(active.languages, ["es", "fr"]);
        Ok(())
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
