//! A profile and every portable Classic user tree carry the same ruleset.
//! Unmarked save trees predate this feature and always mean Redux.
use mido::{saves::Session, Result};
use std::{fs, io::ErrorKind, path::Path, str::FromStr};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Campaign {
    #[default]
    Redux,
    ClassicPreview,
}

impl FromStr for Campaign {
    type Err = &'static str;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "redux" => Ok(Self::Redux),
            "classic-preview" => Ok(Self::ClassicPreview),
            _ => Err("Use --campaign redux or classic-preview (experimental, incomplete rules)"),
        }
    }
}

const PORTABLE: &str = ".demonica-campaign";
const WRONG: &str = "Different or unknown campaign. Keep the original save tree together and choose a matching --campaign or another --data directory.";

fn exists(path: &Path, dir: bool) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if (dir && m.is_dir()) || (!dir && m.is_file()) => Ok(true),
        Ok(_) => Err(format!("Invalid campaign entry {}", path.display()).into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

impl Campaign {
    pub fn launcher_dir(self, root: std::path::PathBuf) -> Result<std::path::PathBuf> {
        if self == Self::Redux {
            return Ok(root);
        }
        let path = root.join(self.id());
        exists(&path, true)?;
        Ok(path)
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::Redux => "redux",
            Self::ClassicPreview => "classic-preview-v1",
        }
    }

    pub(crate) fn check(self, path: &Path) -> Result<bool> {
        let present = exists(path, false)?;
        if present && fs::read_to_string(path)?.trim() != self.id() {
            return Err(WRONG.into());
        }
        Ok(present)
    }

    pub(crate) fn check_user(self, user: &Path) -> Result<bool> {
        if !exists(user, true)? {
            return Ok(false);
        }
        let marked = self.check(&user.join(PORTABLE))?;
        if !marked && self != Self::Redux && fs::read_dir(user)?.next().transpose()?.is_some() {
            return Err(
                "Unmarked saves are Redux. Start Classic preview in a fresh --data directory."
                    .into(),
            );
        }
        Ok(marked)
    }

    // A checkpoint includes resident guest tables and open layered handles.
    // Never resume these under the other rules, even on a fresh replay tree.
    pub fn check_scene(self, path: &Path) -> Result<()> {
        let source = path.parent().ok_or("Missing checkpoint profile")?;
        let marked = self.check(&source.join("campaign"))?;
        if self != Self::Redux && !marked {
            return Err("Keep a Classic preview checkpoint in its original profile".into());
        }
        self.check_user(&source.join("user"))?;
        Ok(())
    }

    pub fn session(self, data: &Path) -> Result<Session> {
        // Check the pending generation before Mido can recover a restore.
        let marker = data.join("campaign");
        self.check(&marker)?;
        self.check_user(&data.join(".restore-old"))?;
        let guard = Session::acquire(data)?;
        let marked = self.check(&marker)?;
        let user = data.join("user");
        let portable = self.check_user(&user)?;
        if !marked
            && !portable
            && self != Self::Redux
            && (exists(&data.join("setup.json"), false)? || exists(&data.join("backups"), true)?)
        {
            return Err(WRONG.into());
        }
        if !marked {
            crate::setup::atomic(data, "campaign", self.id())?;
        }
        // Leave legacy Redux trees byte-for-byte intact, including their
        // backup digest. Only preview saves need a portable discriminator.
        if self != Self::Redux && !portable {
            crate::setup::atomic(&user, PORTABLE, self.id())?;
        }
        Ok(guard)
    }
}

#[cfg(test)]
mod tests {
    use super::{Campaign::*, *};
    use mido::saves;
    #[test]
    fn legacy_saves_are_redux_and_stay_identical() -> Result<()> {
        let d = tempfile::tempdir()?;
        let data = d.path();
        let user = data.join("user");
        fs::create_dir_all(user.join("extdata"))?;
        fs::write(user.join("extdata/slot"), b"old save")?;
        let before = saves::hash(&user, None)?;
        assert!(ClassicPreview.session(data).is_err());
        assert!(!data.join("campaign").exists());
        let guard = Redux.session(data)?;
        assert!(Redux.session(data).is_err());
        drop(guard);
        assert!(ClassicPreview.session(data).is_err());
        assert_eq!(before, saves::hash(&user, None)?);
        fs::write(data.join("campaign"), "unknown")?;
        assert!(Redux.session(data).is_err());
        assert_eq!(fs::read_to_string(data.join("campaign"))?, "unknown");
        Ok(())
    }

    #[test]
    fn backup_and_portable_restore_cannot_cross_campaigns() -> Result<()> {
        let d = tempfile::tempdir()?;
        let data = d.path();
        let guard = ClassicPreview.session(data)?;
        fs::write(data.join("user/save"), b"one")?;
        let id = saves::backup(data)?.unwrap();
        fs::write(data.join("user/save"), b"two")?;
        saves::restore(data, &id)?;
        drop(guard);
        assert_eq!(fs::read(data.join("user/save"))?, b"one");
        assert!(Redux.session(data).is_err());
        fs::remove_file(data.join("campaign"))?;
        assert!(Redux.session(data).is_err());
        drop(ClassicPreview.session(data)?);
        fs::remove_file(data.join("user").join(PORTABLE))?;
        assert!(ClassicPreview.session(data).is_err());
        Ok(())
    }

    #[test]
    fn checkpoints_stay_with_their_source_rules() -> Result<()> {
        let d = tempfile::tempdir()?;
        let scene = d.path().join("scene-1.local");
        Redux.check_scene(&scene)?;
        assert!(ClassicPreview.check_scene(&scene).is_err());
        drop(ClassicPreview.session(d.path())?);
        ClassicPreview.check_scene(&scene)?;
        assert!(Redux.check_scene(&scene).is_err());
        Ok(())
    }

    #[test]
    fn interrupted_legacy_restore_is_never_adopted_by_preview() -> Result<()> {
        let d = tempfile::tempdir()?;
        let data = d.path();
        fs::create_dir(data.join(".restore-old"))?;
        fs::write(data.join(".restore-old/save"), b"old")?;
        assert!(ClassicPreview.session(data).is_err());
        assert!(data.join(".restore-old/save").is_file());
        drop(Redux.session(data)?);
        assert_eq!(fs::read(data.join("user/save"))?, b"old");
        Ok(())
    }
}
