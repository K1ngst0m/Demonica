//! Persist only Demonica's generated pack. Mido reads PNGs lazily, so keep
//! each published generation at a stable path across F7/F8 and mod reloads.
use super::{asset, Sheet, FONTS, HOST_SHEETS, LIST, MOON, S, STATS, STATUS_UP, UI};
use mido::Result;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::BufReader,
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use zakuro_fs::Title;

// Bump when any generator, sheet mapping or host mask changes.
const GENERATION: &str = "hd-text-v1";

pub(crate) enum Files {
    Cached(PathBuf),
    Temporary(TempDir),
}

impl Files {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Cached(dir) => dir,
            Self::Temporary(dir) => dir.path(),
        }
    }
}

// All supported input files have pinned digests. Check the actual RomFS
// contents even on a hit, without hashing the entire cartridge or trusting
// a pathname, mtime or a previous game's supported title ID.
fn check_sources(game: &Title) -> Result<()> {
    for &(name, digest) in FONTS {
        asset(game, &format!("font/{name}.bcfnt"), digest)?;
    }
    for (path, digest) in [LIST, STATUS_UP, STATS, MOON] {
        asset(game, path, digest)?;
    }
    for &(path, _, _, digest) in UI {
        asset(game, path, digest)?;
    }
    Ok(())
}

// Include the mapping and the complete directory listing. An extra PNG
// with a matching texture ID can otherwise win over the generated file.
fn digest(dir: &Path) -> Result<[u8; 32]> {
    let mut sum = Sha256::new();
    sum.update(GENERATION);
    for folder in ["", "Fonts", "Interface"] {
        let path = if folder.is_empty() {
            dir.to_owned()
        } else {
            dir.join(folder)
        };
        if !path.symlink_metadata()?.is_dir() {
            return Err("Invalid HD cache directory".into());
        }
        let mut entries = fs::read_dir(path)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Invalid HD cache name")?;
            if folder.is_empty() && matches!(name.as_str(), "Fonts" | "Interface" | "digest") {
                continue;
            }
            if !entry.file_type()?.is_file() {
                return Err("Unexpected HD cache entry".into());
            }
            let mut file = fs::File::open(entry.path())?;
            sum.update(format!("{folder}/{name}\0"));
            sum.update(file.metadata()?.len().to_le_bytes());
            std::io::copy(&mut file, &mut sum)?;
        }
    }
    Ok(sum.finalize().into())
}

// The immersive compositor also draws six of the GPU sheets directly.
// Decode their *unflipped* masks before exposing any of them to the game.
fn restore(dir: &Path) -> Result<()> {
    let stamp = dir.join("digest");
    let meta = stamp.symlink_metadata()?;
    if !meta.is_file() || meta.len() != 32 || fs::read(stamp)? != digest(dir)? {
        return Err("Incomplete HD text cache".into());
    }
    #[derive(serde::Deserialize)]
    struct Mapping {
        textures: BTreeMap<String, String>,
    }
    let pack: Mapping = serde_json::from_slice(&fs::read(dir.join("pack.json"))?)?;
    let mut ready = Vec::new();
    for &(name, slot, w, h) in HOST_SHEETS {
        let (id, _) = pack
            .textures
            .iter()
            .find(|(_, file)| *file == name)
            .ok_or("Missing HD interface mask")?;
        let file = BufReader::new(fs::File::open(dir.join(name))?);
        let mut reader = png::Decoder::new(file).read_info()?;
        let info = reader.info();
        let (width, height) = (info.width as usize, info.height as usize);
        if info.color_type != png::ColorType::Rgba
            || info.bit_depth != png::BitDepth::Eight
            || (width, height) != (w * S, h * S)
        {
            return Err("Invalid HD interface mask".into());
        }
        let mut pixels = vec![[0; 4]; width * height];
        reader.next_frame(pixels.as_flattened_mut())?;
        ready.push((
            slot,
            Sheet {
                key: u64::from_str_radix(id, 16)?,
                pitch: width,
                pixels,
            },
        ));
    }
    for (slot, sheet) in ready {
        let _ = slot.set(sheet);
    }
    Ok(())
}

fn generate(game: &Title, dir: &Path) -> Result<()> {
    fs::create_dir(dir.join("Fonts"))?;
    fs::create_dir(dir.join("Interface"))?;
    super::write(game, false, |name, bytes| {
        Ok(fs::write(dir.join(name), bytes)?)
    })
}

// Serialize publishers, never readers. If another launch finished first,
// keep its complete generation. Only replace our own cache directory.
fn publish(cache: &Path, dir: &Path, stage: &Path) -> Result<()> {
    fs::write(stage.join("digest"), digest(stage)?)?;
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("hd-text.lock"))?;
    lock.try_lock()?;
    let old = tempfile::tempdir_in(cache)?;
    if dir.try_exists()? {
        if !dir.symlink_metadata()?.is_dir() {
            return Err("HD cache path is not a directory".into());
        }
        if restore(dir).is_ok() {
            return Ok(());
        }
        if !dir.join("digest").is_file()
            && !dir.join("pack.json").is_file()
            && dir.read_dir()?.next().is_some()
        {
            return Err("Unrecognized directory at HD cache path".into());
        }
        fs::rename(dir, old.path().join("invalid"))?;
    }
    fs::rename(stage, dir)?;
    log::info!("Built HD text cache");
    Ok(())
}

pub(crate) fn open(root: &Path, game: &Title) -> Result<Files> {
    if game.program_id() != 0x0004_0000_001c_d200 {
        return Err("Expected Strange Journey Redux (USA)".into());
    }
    let cache = root.join("cache");
    let dir = cache.join(GENERATION);
    if dir.is_dir() {
        check_sources(game)?;
        if restore(&dir).is_ok() {
            log::info!("Reused HD text cache");
            return Ok(Files::Cached(dir));
        }
    }
    let staging = || -> Result<TempDir> {
        fs::create_dir_all(&cache)?;
        let stage = tempfile::tempdir_in(&cache)?;
        generate(game, stage.path())?;
        Ok(stage)
    };
    let stage = match staging() {
        Ok(stage) => stage,
        Err(e) if e.is::<std::io::Error>() => {
            log::warn!("HD text cache unavailable ({e}). Using temporary files.");
            let temp = tempfile::tempdir()?;
            generate(game, temp.path())?;
            return Ok(Files::Temporary(temp));
        }
        Err(e) => return Err(e),
    };
    if let Err(e) = publish(&cache, &dir, stage.path()) {
        log::warn!("Could not publish HD text cache ({e}). Using temporary files.");
        return Ok(Files::Temporary(stage));
    }
    Ok(Files::Cached(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_covers_content_names_and_extra_files() -> Result<()> {
        let t = tempfile::tempdir()?;
        let d = t.path();
        fs::create_dir(d.join("Fonts"))?;
        fs::create_dir(d.join("Interface"))?;
        fs::write(d.join("pack.json"), b"map")?;
        let font = d.join("Fonts/0.png");
        fs::write(&font, b"abc")?;
        let expected = digest(d)?;
        fs::write(d.join("digest"), expected)?;
        assert_eq!(digest(d)?, expected);
        fs::write(&font, b"abd")?;
        assert_ne!(digest(d)?, expected);
        fs::write(&font, b"abc")?;
        fs::rename(&font, d.join("Interface/0.png"))?;
        assert_ne!(digest(d)?, expected);
        fs::rename(d.join("Interface/0.png"), &font)?;
        fs::write(d.join("Fonts/1.png"), b"")?;
        assert_ne!(digest(d)?, expected);
        fs::remove_file(d.join("Fonts/1.png"))?;
        fs::write(d.join("pack.json"), b"Map")?;
        assert_ne!(digest(d)?, expected);
        Ok(())
    }

    #[test]
    #[ignore = "requires DEMONICA_TEST_REDUX"]
    fn warm_cache_preserves_files_and_repairs_damaged_masks() -> Result<()> {
        let path = std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux image")?;
        let game = Title::load(Path::new(&path))?;
        let root = tempfile::tempdir()?;
        let dir = root.path().join("cache").join(GENERATION);
        assert_eq!(open(root.path(), &game)?.path(), dir);
        let mask = dir.join(HOST_SHEETS[0].0);
        let expected = fs::read(&mask)?;
        let timestamp = || fs::metadata(&mask)?.modified();
        fs::File::options()
            .write(true)
            .open(&mask)?
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000))?;
        let before = timestamp()?;
        restore(&dir)?;
        assert_eq!(open(root.path(), &game)?.path(), dir);
        assert_eq!(timestamp()?, before);
        fs::write(&mask, vec![0; expected.len()])?;
        assert!(restore(&dir).is_err());
        assert_eq!(open(root.path(), &game)?.path(), dir);
        assert_eq!(fs::read(mask)?, expected);
        restore(&dir)?;

        let blocked = tempfile::tempdir()?;
        fs::write(blocked.path().join("cache"), b"keep")?;
        let session = open(blocked.path(), &game)?;
        assert!(matches!(session, Files::Temporary(_)));
        assert_eq!(digest(session.path())?, digest(&dir)?);
        assert_eq!(fs::read(blocked.path().join("cache"))?, b"keep");
        Ok(())
    }
}
