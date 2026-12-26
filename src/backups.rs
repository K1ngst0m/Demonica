//! Mido copies and verifies the entire user tree. Only the SJ slot headers and
//! the distinction between a field save and the first normal slot live here.
pub mod emulator;
use crate::campaign::Campaign;
use mido::{saves, Result};
use std::{
    fs::File,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq)]
pub struct Slot {
    pub number: u8, // zero is FIELD SAVE
    pub level: u8,
    pub clear: bool,
    pub seconds: u32,
}
impl Slot {
    pub fn duration(&self) -> String {
        let t = self.seconds;
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    }
}
fn path(root: &Path, number: u8) -> PathBuf {
    if number == 1 {
        root.join("savedata/00040000001CD200/sj00.sav")
    } else {
        root.join(format!(
            "extdata/0000000000001CD2/sj/sj{:02}.sav",
            number.saturating_sub(1)
        ))
    }
}
pub fn backup(data: &Path) -> Result<Option<String>> {
    // A newly initialized Classic profile already has a campaign marker.
    let user = data.join("user");
    for i in 0..=20 {
        if path(&user, i).try_exists()? {
            return saves::backup(data);
        }
    }
    Ok(None)
}
const SLOT_SIZE: u64 = 43_208;
fn header(number: u8, b: &[u8], size: u64) -> Result<Slot> {
    if size != SLOT_SIZE
        || b.len() < 0x3c
        || b[4..10] != [0xad, 0, 0, 0, 7, 0]
        || !(1..=99).contains(&b[0x2c])
        || !matches!(b[0x2e], 1..=4)
    {
        return Err("Unrecognized Strange Journey save".into());
    }
    Ok(Slot {
        number,
        level: b[0x2c],
        clear: b[0x2e] == 4,
        seconds: u32::from_le_bytes(b[0x38..0x3c].try_into().unwrap()),
    })
}

pub fn preview(data: &Path, campaign: Campaign, id: &str) -> Result<Vec<Slot>> {
    saves::check(data, id)?;
    let root = data.join("backups").join(id);
    campaign.check_user(&root)?;
    let mut slots = Vec::new();
    for number in 0..=20 {
        let mut file = match File::open(path(&root, number)) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        let mut b = [0u8; 0x3c];
        file.read_exact(&mut b)?;
        slots.push(header(number, &b, file.metadata()?.len())?);
    }
    if slots.is_empty() {
        return Err("No save slots in backup".into());
    }
    Ok(slots)
}
pub fn prepare(data: &Path, campaign: Campaign, id: &str) -> Result<saves::Prepared> {
    // Files may have changed since the menu opened. Verify again and reserve
    // space for the current saves while it is still possible to resume play.
    preview(data, campaign, id)?;
    let pending = saves::Prepared::stage(data, id)?;
    saves::backup(data)?;
    Ok(pending)
}

#[derive(Debug)]
pub enum Command {
    Create,
    List,
    Restore(String),
}
impl Command {
    pub fn run(&self, data: &Path, campaign: Campaign) -> Result<()> {
        if !data.is_dir() {
            return Err("Save profile not found".into());
        }
        let _session = campaign.session(data)?;
        match self {
            Self::Create => println!("backup={}", backup(data)?.ok_or("No saves to back up yet")?),
            Self::List => {
                for id in saves::list(data)?.into_iter().rev() {
                    match preview(data, campaign, &id) {
                        Ok(slots) => {
                            println!("{id}");
                            for s in slots {
                                let name = if s.number == 0 {
                                    "FIELD SAVE".into()
                                } else {
                                    format!("File {:02}", s.number)
                                };
                                println!(
                                    "  {name}  Lv.{}  {}{}",
                                    s.level,
                                    s.duration(),
                                    if s.clear { "  Clear Data" } else { "" }
                                );
                            }
                        }
                        Err(e) => println!("{id}  Unavailable ({e})"),
                    }
                }
            }
            Self::Restore(id) => prepare(data, campaign, id)?.commit(data)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use Campaign::{ClassicPreview, Redux};
    fn put(root: &Path, number: u8, kind: u8, seconds: u32) -> Result<()> {
        let dest = path(root, number);
        fs::create_dir_all(dest.parent().unwrap())?;
        let mut b = [0; 43_208];
        b[4..10].copy_from_slice(&[0xad, 0, 0, 0, 7, 0]);
        b[0x2c] = 66;
        b[0x2e] = kind;
        b[0x38..0x3c].copy_from_slice(&seconds.to_le_bytes());
        fs::write(dest, b)?;
        Ok(())
    }
    #[test]
    fn field_and_first_file_are_distinct_and_clear_is_not_the_newest_slot_number() -> Result<()> {
        let d = tempfile::tempdir()?;
        let data = d.path();
        let _lock = Redux.session(data)?;
        let tree = data.join("user");
        for (n, kind, t) in [(0, 3, 91533), (1, 1, 1884), (7, 4, 94390), (20, 2, 15000)] {
            put(&tree, n, kind, t)?;
        }
        let id = backup(data)?.unwrap();
        let slots = preview(data, Redux, &id)?;
        assert_eq!(
            slots.iter().map(|s| s.number).collect::<Vec<_>>(),
            vec![0, 1, 7, 20]
        );
        assert_eq!(slots[0].duration(), "25:25:33");
        assert_eq!(slots[1].duration(), "0:31:24");
        assert!(slots[2].clear);
        assert_eq!(slots[2].duration(), "26:13:10");
        assert!(prepare(data, ClassicPreview, &id).is_err());
        put(&tree, 1, 1, 4500)?;
        let current = saves::hash(&tree, None)?;
        let pending = prepare(data, Redux, &id)?;
        assert_eq!(saves::hash(&tree, None)?, current);
        pending.commit(data)?;
        assert_eq!(preview(data, Redux, &backup(data)?.unwrap())?, slots);
        assert!(saves::list(data)?.iter().any(|i| i.ends_with(&current.0)));
        Ok(())
    }
    #[test]
    fn damaged_changed_and_wrong_campaign_snapshots_cannot_be_restored() -> Result<()> {
        let d = tempfile::tempdir()?;
        let data = d.path();
        let _lock = ClassicPreview.session(data)?;
        let tree = data.join("user");
        assert!(backup(data)?.is_none());
        put(&tree, 20, 1, 789)?;
        let id = backup(data)?.unwrap();
        assert_eq!(preview(data, ClassicPreview, &id)?.len(), 1);
        assert!(prepare(data, Redux, &id).is_err());
        let now = saves::hash(&tree, None)?;
        put(&data.join("backups").join(&id), 20, 1, 790)?;
        assert!(prepare(data, ClassicPreview, &id).is_err());
        assert!(prepare(data, ClassicPreview, "../user").is_err());
        assert_eq!(saves::hash(&tree, None)?, now);
        Ok(())
    }
    #[test]
    fn save_cli_selects_one_campaign_without_mounting_a_cartridge() {
        let parse = |args: &[&str]| crate::options::Options::parse(args.iter().map(Into::into));
        assert!(parse(&["--list-backups", "--campaign", "classic-preview"]).is_ok());
        assert!(parse(&["--backup", "--restore", "id"]).is_err());
        assert!(parse(&["--backup", "--verify"]).is_err());
        assert!(parse(&["--restore", "id", "--raw-replay", "tape"]).is_err());
    }
}
