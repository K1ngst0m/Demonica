//! One texture library for both campaigns. Explicit packs and recordings
//! bypass it so a desktop preference cannot change a replay.
use crate::{options::Options, Result};
use mido::{mods::safe_path, saves::Session};
use std::path::Path;

pub mod textures {
    const PREWARM_BY_DEFAULT: bool = true;
    use crate::{redux::USA as TITLE, Result};
    use mido::i18n as text;
    include!("../engine/adapters/textures/library.rs");
    impl Entry {
        pub(crate) fn folder(&self, data: &std::path::Path) -> std::path::PathBuf {
            root(data).join(&self.directory)
        }
    }
}

pub fn managed(o: &Options) -> bool {
    o.replay_pack || (o.textures.is_none() && o.replay.is_none() && !o.headless && !o.console)
}

pub fn lock(o: &Options, data: &Path) -> Result<Option<Session>> {
    if !o.prepare && !managed(o) && !o.use_packages() {
        return Ok(None);
    }
    let root = o.preferences_dir()?;
    // Launcher Redux and explicit --data already hold the library lock.
    (root != data).then(|| Session::lock(&root)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_art_and_replays_never_mount_the_players_library() {
        assert!(managed(&Options::default()));
        for flags in [
            "--raw-replay lane.txt",
            "--textures folder",
            "--console",
            "--headless --frames 30",
        ] {
            let o = Options::parse(flags.split_whitespace().map(Into::into))
                .unwrap()
                .unwrap();
            assert!(!managed(&o));
        }
    }

    #[test]
    fn managed_replays_require_an_explicit_bounded_profile() {
        let parse = |s: &str| Options::parse(s.split_whitespace().map(Into::into));
        for s in [
            "--replay-pack",
            "--replay-pack --raw-replay a --frames 5",
            "--replay-pack --data d --raw-replay a --frames 5 --textures other",
            "--replay-pack --data d --raw-replay a --frames 5 --safe-mode",
        ] {
            assert!(parse(s).is_err(), "{s}");
        }
        let o = parse("--replay-pack --data d --raw-replay a --frames 5")
            .unwrap()
            .unwrap();
        assert!(managed(&o));
    }

    #[test]
    fn a_failed_setup_restores_the_previous_pack_without_touching_either_campaign() -> Result<()> {
        use mido::mods::transaction::Batch;
        use std::fs;
        let temp = tempfile::tempdir()?;
        let root = temp.path().join("data");
        let source = temp.path().join("Pack");
        fs::create_dir(&source)?;
        for dir in ["user", "classic-preview-v1/user"] {
            fs::create_dir_all(root.join(dir))?;
            fs::write(root.join(dir).join("save"), dir)?;
        }
        let _guard = Session::lock(&root)?;
        let image = source.join("tex1_8x8_AB_0.png");
        let write = |v| crate::save(&image, &(vec![v; 256].into(), 8, 8));
        write(80)?;
        let mut first = Batch::new(&root);
        textures::install_into(&root, &source, &mut first)?;
        first.finish()?;
        let index = root.join("texture-packs/library.json");
        let before = fs::read(&index)?;
        write(160)?;
        {
            let mut update = Batch::new(&root);
            textures::install_into(&root, &source, &mut update)?;
            assert_ne!(fs::read(&index)?, before);
            // A later step in Setup fails before the receipt can commit.
        }
        assert_eq!(fs::read(&index)?, before);
        let lib = textures::Library::read(&root)?;
        assert_eq!(lib.packs[0].open_with(&root, None).unwrap().counts().0, 1);
        for dir in ["user", "classic-preview-v1/user"] {
            assert_eq!(fs::read_to_string(root.join(dir).join("save"))?, dir);
        }
        Ok(())
    }
}
