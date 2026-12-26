//! SJ has two sj00.sav files. The cartridge holds File 01 and the
//! SD archive holds the field save and Files 02–20. Pair by ID0/ID1.
use super::{header, path, Campaign, Slot, SLOT_SIZE};
use mido::{saves, Result};
use std::{
    env, fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};
use tempfile::TempDir;

const CART: &str = "title/00040000/001cd200/data/00000001";
const SD: &str = "extdata/00000000/00001CD2/user/sj";

fn ids(parent: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let id = entry.file_name();
            let name = id.to_str()?;
            (name.len() == 32
                && name.bytes().all(|b| b.is_ascii_hexdigit())
                && entry.file_type().ok()?.is_dir())
            .then(|| entry.path())
        })
}

// Citra's title directory and the extdata ID can have opposite case on
// Linux. Never guess if there are two different archives for the same ID.
fn archive(root: &Path, name: &str) -> Result<Option<PathBuf>> {
    let mut p = root.to_path_buf();
    for component in name.split('/') {
        let mut next = p.join(component);
        if matches!(component, "001cd200" | "00001CD2") {
            let other = p.join(if component == "001cd200" {
                "001CD200"
            } else {
                "00001cd2"
            });
            if !next.try_exists()? {
                next = other;
            } else if other.try_exists()? && next.canonicalize()? != other.canonicalize()? {
                return Err("Ambiguous save archive".into());
            }
        }
        match next.symlink_metadata() {
            Ok(meta) if meta.is_dir() => p = next,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            _ => return Err("Invalid archive folder".into()),
        }
    }
    Ok(Some(p))
}

fn scan(cards: &Path, out: &mut Vec<PathBuf>) {
    for profile in ids(cards).flat_map(|p| ids(&p)) {
        if [CART, SD]
            .iter()
            .any(|dir| archive(&profile, dir).ok().flatten().is_some())
        {
            out.push(profile);
        }
    }
}

pub fn discover() -> Vec<PathBuf> {
    let mut bases: Vec<_> = ["XDG_DATA_HOME", "APPDATA"]
        .into_iter()
        .filter_map(env::var_os)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .collect();
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        for sub in [
            ".local/share",
            "Library/Application Support",
            ".var/app/org.citra_emu.citra/data",
            ".var/app/org.azahar_emu.Azahar/data",
        ] {
            bases.push(home.join(sub));
        }
    }
    let mut found = vec![];
    for base in bases {
        for app in ["citra-emu", "azahar-emu", "Citra", "Azahar"] {
            scan(&base.join(app).join("sdmc/Nintendo 3DS"), &mut found);
        }
    }
    found.sort();
    found.dedup();
    found
}

pub fn locate(folder: &Path) -> Result<Vec<PathBuf>> {
    let folder = folder.canonicalize()?;
    let mut found = vec![];
    for suffix in ["sdmc/Nintendo 3DS", "Nintendo 3DS", ""] {
        scan(&folder.join(suffix), &mut found);
    }
    for profile in folder.ancestors().take(6) {
        let rel = folder
            .strip_prefix(profile)?
            .to_string_lossy()
            .replace('\\', "/");
        if [CART, SD].iter().any(|dir| {
            (rel.is_empty() || dir.eq_ignore_ascii_case(&rel))
                && archive(profile, dir).ok().flatten().is_some()
        }) {
            found.push(profile.to_owned());
        }
    }
    found.sort();
    found.dedup();
    Ok(found)
}

#[derive(PartialEq)]
pub struct Import {
    root: PathBuf,
    files: Vec<(Slot, Vec<u8>)>,
}

impl Import {
    pub fn read(root: &Path, data: &Path) -> Result<Self> {
        let root = root.canonicalize()?;
        let local = data.canonicalize()?;
        if root.starts_with(&local) || local.starts_with(&root) {
            return Err("Overlapping save folders".into());
        }
        let cart = archive(&root, CART)?;
        let sd = archive(&root, SD)?;
        let mut files = vec![];
        for number in 0u8..=20 {
            let Some(dir) = (if number == 1 { &cart } else { &sd }) else {
                continue;
            };
            let file = dir.join(format!("sj{:02}.sav", number.saturating_sub(1)));
            match file.symlink_metadata() {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Ok(m) if m.is_file() && m.len() == SLOT_SIZE => (),
                _ => return Err("Invalid emulator save".into()),
            }
            let mut bytes = Vec::with_capacity(SLOT_SIZE as usize);
            fs::File::open(file)?
                .take(SLOT_SIZE + 1)
                .read_to_end(&mut bytes)?;
            let slot = header(number, &bytes, bytes.len() as u64)?;
            files.push((slot, bytes));
        }
        if files.is_empty() {
            return Err("No Redux saves found".into());
        }
        Ok(Self { root, files })
    }

    pub fn slots(&self) -> impl Iterator<Item = &Slot> {
        self.files.iter().map(|(slot, _)| slot)
    }

    pub fn stage(&self, data: &Path, campaign: Campaign) -> Result<TempDir> {
        if campaign != Campaign::Redux {
            return Err("Import into Redux only".into());
        }
        let user = data.join("user");
        campaign.check_user(&user)?;
        if !Self::read(&self.root, data).is_ok_and(|again| &again == self) {
            return Err(mido::i18n::SOURCE_CHANGED.into());
        }
        let stage = tempfile::tempdir_in(data)?;
        let candidate = stage.path().join("user");
        if user.try_exists()? {
            saves::hash(&user, Some(&candidate))?;
        }
        // Only replace the game's own slots. Do not import emulator
        // metadata. Format both archives just as a clean AJ9E launch does.
        for (name, info) in [
            ("savedata/00040000001CD200", [0x40000u32, 0, 4, 0]),
            ("extdata/0000000000001CD2", [0, 2, 256, 0]),
        ] {
            fs::create_dir_all(candidate.join(name))?;
            fs::write(
                candidate.join(format!("{name}.format")),
                info.map(u32::to_le_bytes).concat(),
            )?;
        }
        fs::create_dir_all(candidate.join("extdata/0000000000001CD2/sj"))?;
        for n in 0..=20 {
            let dst = path(&candidate, n);
            if dst.try_exists()? {
                fs::remove_file(dst)?;
            }
        }
        for (slot, b) in &self.files {
            fs::write(path(&candidate, slot.number), b)?;
        }
        // Reserve space for rollback before releasing the running guest.
        saves::backup(data)?;
        Ok(stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(dir: &Path, n: u8, level: u8) -> Result<PathBuf> {
        let file = dir.join(format!("sj{n:02}.sav"));
        fs::create_dir_all(dir)?;
        let mut b = vec![0; SLOT_SIZE as usize];
        b[4..10].copy_from_slice(&[0xad, 0, 0, 0, 7, 0]);
        b[0x2c] = level;
        b[0x2e] = if level == 66 { 4 } else { 1 };
        b[0x38..0x3c].copy_from_slice(&9130u32.to_le_bytes());
        fs::write(&file, b)?;
        Ok(file)
    }

    #[test]
    fn preview_pairs_both_sj00_files_and_never_borrows_from_another_profile() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path().join("game");
        let _lock = Campaign::Redux.session(&data)?;
        let sdmc = dir.path().join("sdmc");
        let cards = sdmc.join("Nintendo 3DS").join("a".repeat(32));
        let a = cards.join("1".repeat(32));
        let b = cards.join("2".repeat(32));
        let cart = a.join(CART.replace("cd", "CD"));
        let extra = a.join(SD.to_lowercase());
        put(&cart, 0, 12)?;
        let field = put(&extra, 0, 65)?;
        put(&extra, 6, 66)?;
        put(&extra, 19, 70)?;
        put(&b.join(SD), 1, 25)?;
        assert_eq!(locate(&sdmc)?, [a.clone(), b]);
        for dir in [&a, &cart, &extra] {
            assert_eq!(locate(dir)?, [a.clone()]);
        }
        let imp = Import::read(&a, &data)?;
        assert_eq!(
            imp.slots()
                .map(|s| (s.number, s.level, s.clear, s.seconds))
                .collect::<Vec<_>>(),
            [
                (0, 65, false, 9130),
                (1, 12, false, 9130),
                (7, 66, true, 9130),
                (20, 70, false, 9130)
            ]
        );
        assert!(imp.stage(&data, Campaign::ClassicPreview).is_err());
        // A file can change without affecting its preview or length.
        let mut x = fs::read(&field)?;
        x[500] = 1;
        fs::write(&field, x)?;
        assert!(imp.stage(&data, Campaign::Redux).is_err());
        assert!(saves::list(&data)?.is_empty());
        fs::write(&field, [0; 4])?;
        assert!(Import::read(&a, &data).is_err());
        Ok(())
    }

    #[test]
    fn importing_replaces_all_slots_only_after_confirmation_and_keeps_a_rollback() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path().join("game");
        let _lock = Campaign::Redux.session(&data)?;
        let user = data.join("user");
        let profile = dir.path().join("emulator");
        put(path(&user, 1).parent().unwrap(), 0, 1)?;
        put(path(&user, 20).parent().unwrap(), 19, 2)?;
        fs::write(user.join("keep"), b"unrelated")?;
        let old = saves::hash(&user, None)?;
        let source = put(&profile.join(CART), 0, 66)?;
        let imp = Import::read(&profile, &data)?;
        let stage = imp.stage(&data, Campaign::Redux)?;
        assert_eq!(saves::hash(&user, None)?, old);
        saves::publish(&data, &stage.path().join("user"))?;
        assert_eq!(fs::read(path(&user, 1))?, fs::read(source)?);
        assert!(!path(&user, 20).exists());
        assert_eq!(fs::read(user.join("keep"))?, b"unrelated");
        let ids = saves::list(&data)?;
        assert_eq!(ids.len(), 1);
        saves::restore(&data, &ids[0])?;
        assert_eq!(saves::hash(&user, None)?, old);
        Ok(())
    }
}
