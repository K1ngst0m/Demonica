//! Import selected fields from matching US combat records. Preserve native
//! references, trailing data and every ID which did not survive the port.
mod affinity;
mod ai;
mod equipment;
mod ranks;
use super::{events, story, Cartridge};
use mido::Result;
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path, sync::Arc};
use zakuro_fs::{layered::Donor, RomImage, Title};

const FUSION: &str = "Camp/Unite/UniteTable.tbb";
const SOURCES: &str = "Camp/Unite/InheritTable.tbb";
const SKILLS: &str = "Skill/SkillData.tbb";
const BASE: &str = "Enemy/NKMBaseTable.tbb";
const ENCOUNTERS: &str = "Enemy/EncountData.tbb";

fn word(b: &[u8], offset: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(
        b.get(offset..offset + 4)
            .ok_or("Short TBB header")?
            .try_into()?,
    ) as usize)
}

fn records(b: &[u8], index: usize, declared: usize, size: usize) -> Result<usize> {
    if !b.starts_with(b"TBB1") || word(b, 8)? <= index || word(b, 12)? != b.len() {
        return Err("Unsupported TBB directory".into());
    }
    let offset = word(b, 16 + index * 4)?;
    let block = b.get(offset..).ok_or("Invalid TBL pointer")?;
    if !block.starts_with(b"TBL1")
        || word(block, 4)? != 16
        || word(block, 8)? != size
        || word(block, 12)? != declared
        || block.len() < 16 + size
    {
        return Err("Unexpected TBB record layout".into());
    }
    Ok(offset + 16)
}

fn translate_enemy(ds: &[u8], game: &mut [u8], id: u16) -> Result<()> {
    let src = &ds[usize::from(id) * 128..];
    let dst = &mut game[usize::from(id) * 136..];
    if !src.starts_with(&id.to_le_bytes())
        || src[..4] != dst[..4]
        || src[0x26..0x28] != dst[0x26..0x28]
        || src[0x6a..0x6c] != dst[0x6a..0x6c]
    {
        return Err(format!("Mismatched battle record #{id}").into());
    }
    // HP, MP and the five 16-bit base stats precede version-specific flags.
    dst[4..22].copy_from_slice(&src[4..22]);
    println!(
        "ds_actor={id} hp={} mp={} strength={}",
        word(src, 4)?,
        word(src, 8)?,
        u16::from_le_bytes(src[12..14].try_into()?)
    );
    Ok(())
}

fn battles(ds: &[u8], game: &mut [u8], ds_enc: &[u8], game_enc: &[u8]) -> Result<()> {
    let old = records(ds, 1, 128, 491 * 128)?;
    let new = records(game, 1, 136, 600 * 136)?;
    let a = records(ds_enc, 3, 52, 101 * 52)?;
    // The Redux header still declares 52. Its 145 entries take 8120 bytes.
    // Validate scripted allies too. Jimenez moved from #419 to #434 in
    // Bifrons's encounter. Never copy the DS references into the Redux row.
    let b = records(game_enc, 3, 52, 145 * 56)?;
    for (entry, id, event, ally, new_ally) in [
        (5, 435u16, "BtlEvent01", 418u16, 418u16),
        (6, 436, "0", 0, 0),
        (15, 422, "BtlEvent02", 419, 434),
    ] {
        for (row, partner) in [
            (&ds_enc[a + entry * 52..], ally),
            (&game_enc[b + entry * 56..], new_ally),
        ] {
            if row[8..10] != id.to_le_bytes()
                || row[28..44].split(|v| *v == 0).next() != Some(event.as_bytes())
                || row[44..46] != partner.to_le_bytes()
            {
                return Err(format!("Unexpected battle #{entry}").into());
            }
        }
        translate_enemy(&ds[old..], &mut game[new..], id)?;
    }
    // Story and repeat encounters share the same script. The second
    // Ouroboros form (#405, encounter 31) has its own AI.
    for (entry, id) in [(25, 403u16), (26, 404), (83, 403), (84, 404)] {
        if ds_enc[a + entry * 52 + 8..][..2] != id.to_le_bytes()
            || game_enc[b + entry * 56 + 8..][..2] != id.to_le_bytes()
        {
            return Err(format!("Unexpected enemy in battle #{entry}").into());
        }
    }
    // Gore participates on the allied side of encounter 5.
    translate_enemy(&ds[old..], &mut game[new..], 418)
}

// These Enemy Search species contribute zero base EXP on DS. The guest
// sums each defeated enemy separately, so a mixed group still awards the
// other enemies' EXP. Alciel (#79) lacks a matching DS encounter.
fn search_exp(ds: &[u8], game: &mut [u8]) -> Result<()> {
    let old = records(ds, 1, 128, 491 * 128)?;
    let new = records(game, 1, 136, 600 * 136)?;
    for id in [
        20, 72, 73, 128, 129, 131, 132, 134, 179, 180, 240, 293, 355, 356, 357, 358, 359, 362, 363,
        364, 365,
    ] {
        let src = &ds[old + id * 128..][..128];
        let dst = &mut game[new + id * 136..][..136];
        if src[..2] != (id as u16).to_le_bytes()
            || src[..3] != dst[..3]
            || src[4..22] != dst[4..22]
            || src[108..128] != dst[112..132]
            || src[96..100] != dst[96..100]
            || src[92..96] != [0; 4]
        {
            return Err(format!("Mismatched Enemy Search record #{id}").into());
        }
        dst[92..96].copy_from_slice(&src[92..96]);
    }
    Ok(())
}

const ANTLIA_MAPS: [&str; 3] = [
    "Dungeon/Ypm/Map01_01_ypm.cmp",
    "Dungeon/Ypm/Map01_02_ypm.cmp",
    "Dungeon/Ypm/Map01_03_ypm.cmp",
];

// The GIM 3 record holds the accessible sides and a percentage, used for
// both the quote and the debit. Only reuse a DS stream if the decoded
// Redux map differs only in Antlia's half-price rate.
fn verify_heal_spot(ds: &[u8], redux: &[u8]) -> Result<()> {
    let original = super::unpack(ds).ok_or("Invalid DS map")?;
    let mut map = super::unpack(redux).ok_or("Invalid Redux map")?;
    let at = map
        .windows(8)
        .position(|r| r.starts_with(b"GIM\x03"))
        .ok_or("Missing Antlia heal spot")?
        + 5;
    if !map.starts_with(b"YMFM") || map[at..at + 2] != [50, 0] {
        return Err("Unexpected Antlia heal spot rate".into());
    }
    map[at] = 100;
    if map != original {
        return Err("Mismatched Antlia floor".into());
    }
    Ok(())
}

// Antlia 1F uses pools 0, 1 and 2. B1F shares 2. Redux maps 09_06
// through 09_10 also reference these pools. Keep all formation IDs,
// including Redux-only group 458, and transfer only the draw weights.
fn encounter_weights(ds: &[u8], game: &mut [u8]) -> Result<()> {
    let old = records(ds, 1, 106, 173 * 106)?;
    let new = records(game, 1, 106, 217 * 106)?;
    let a = records(ds, 2, 24, 611 * 24)?;
    let b = records(game, 2, 24, 772 * 24)?;
    for pool in 0..3 {
        let src = &ds[old + 106 * pool..][..106];
        let pos = new + 106 * pool;
        if src[..6] != game[pos..pos + 6] {
            return Err("Unexpected encounter pool header".into());
        }
        for at in (6..106).step_by(4) {
            let group = usize::from(u16::from_le_bytes(src[at..at + 2].try_into()?));
            let target = &game[pos + at..pos + at + 2];
            if group == 0 {
                // An empty DS slot can correspond to Tangata Manu + Angel.
                // DS formation 458 is Frost Ace and must never be imported.
                if src[at + 2..at + 4] != [0, 0]
                    || (target != [0, 0] && target != 458u16.to_le_bytes())
                {
                    return Err("Unexpected extra encounter group".into());
                }
            } else if !matches!(group, 10..=18 | 455..=457)
                || target != &src[at..at + 2]
                || ds[a + group * 24..][..24] != game[b + group * 24..][..24]
            {
                return Err(format!("Mismatched encounter group #{group}").into());
            }
            game[pos + at + 2..pos + at + 4].copy_from_slice(&src[at + 2..at + 4]);
        }
    }
    Ok(())
}

fn skill_parameters(ds: &[u8], game: &mut [u8]) -> Result<()> {
    let old = records(ds, 0, 64, 350 * 64)?;
    let new = records(game, 0, 76, 650 * 76)?;
    // These records differ only at MP, the 16-bit power field, or the
    // byte at +42 shared by physical skills. The following byte at +43
    // controls a different effect. Keep the Redux extension at +64.
    for id in [7u16, 16, 25, 34]
        .into_iter()
        .chain(37..=45)
        .chain(151..=192)
    {
        let i = usize::from(id - 1);
        let src = &ds[old + i * 64..][..64];
        let dst = &mut game[new + i * 76..][..76];
        if src[32..34] != id.to_le_bytes()
            || src[..34] != dst[..34]
            || src[35..40] != dst[35..40]
            || src[43..] != dst[43..64]
        {
            return Err(format!("Mismatched skill #{id}").into());
        }
        if dst[34] != src[34] {
            dst[34] = src[34];
            println!("ds_skill={id} mp={}", dst[34]);
        }
        dst[40..43].copy_from_slice(&src[40..43]);
    }
    // Five gun skills share the same ailment ID at +43 and use +44
    // for its base rate. Preserve Redux gun flags at +36. Heat Shot
    // became Terror Shot, still the Blaster's second skill (fearshot).
    for (id, ailment) in [(234u16, 3), (235, 5), (237, 7), (238, 2), (239, 8)] {
        let i = usize::from(id - 1);
        let src = &ds[old + i * 64..][..64];
        let dst = &mut game[new + i * 76..][..76];
        if src[32..34] != id.to_le_bytes()
            || src[..36] != dst[..36]
            || src[36] != 8
            || dst[36] != 9
            || src[37..44] != dst[37..44]
            || src[43] != ailment
            || src[45..] != dst[45..64]
        {
            return Err(format!("Mismatched gun skill #{id}").into());
        }
        dst[44] = src[44];
    }
    Ok(())
}

fn innate_skills(ds: &Cartridge, demons: &mut [u8], skills: &[u8]) -> Result<()> {
    let base = ds.file("Data/Enemy/NKMBaseTable.tbb")?;
    let old = records(base, 0, 100, 491 * 100)?;
    let new = records(demons, 0, 104, 600 * 104)?;
    let ds_skills = ds.file("Data/Skill/SkillData.tbb")?;
    let active = records(ds_skills, 0, 64, 350 * 64)?;
    let passive = records(ds_skills, 1, 42, 70 * 42)?;
    let active_r = records(skills, 0, 76, 650 * 76)?;
    let passive_r = records(skills, 1, 44, 150 * 44)?;
    // Use species ID, race, level and alignment. The English names of
    // #389 and #394 were swapped. #18 also changed level and growth.
    for id in [218u16, 388, 389, 390, 391, 392, 397, 398, 399] {
        let i = usize::from(id);
        let src = &base[old + i * 100..][..100];
        let dst = &mut demons[new + i * 104..][..104];
        if !src.starts_with(&id.to_le_bytes())
            || src[..6] != dst[..6]
            || src[52..58] != [0; 6]
            || dst[52..58] != [0; 6]
        {
            return Err(format!("Unexpected innate skill list for species #{id}").into());
        }
        for entry in src[46..52].chunks_exact(2) {
            let skill = usize::from(u16::from_le_bytes([entry[0], entry[1]]));
            // The passive table starts at skill 351 in both games.
            let (a, b) = match skill {
                0 => continue,
                1..=350 => (active + (skill - 1) * 64, active_r + (skill - 1) * 76),
                351..=420 => (passive + (skill - 351) * 42, passive_r + (skill - 351) * 44),
                _ => return Err(format!("Invalid innate skill #{skill}").into()),
            };
            if &ds_skills[a + 32..a + 34] != entry
                || ds_skills[a..a + 34] != skills[b..b + 34]
                || (skill > 350 && ds_skills[a + 34..a + 42] != skills[b + 36..b + 44])
            {
                return Err(format!("Mismatched innate skill #{skill}").into());
            }
        }
        // Maya has only two innate skills in the DS release. Preserve
        // that empty slot for the game's subsequent inheritance choices.
        dst[46..52].copy_from_slice(&src[46..52]);
    }
    Ok(())
}

fn morax_recipe(ds: &Cartridge, demons: &[u8], recipes: &mut [u8]) -> Result<()> {
    let base = ds.file("Data/Enemy/NKMBaseTable.tbb")?;
    let unite = ds.file("Data/Camp/Unite/UniteTable.tbb")?;
    let src = records(base, 0, 100, 491 * 100)?;
    let dst = records(demons, 0, 104, 600 * 104)?;
    // Compare species, race, level and alignment. The source-item ID
    // immediately following them has moved even on otherwise identical rows.
    for id in [88u16, 166, 255, 266, 388] {
        let i = usize::from(id);
        let old = &base[src + i * 100..];
        let new = &demons[dst + i * 104..];
        if !old.starts_with(&id.to_le_bytes()) || old[..6] != new[..6] {
            return Err(format!("Mismatched fusion species #{id}").into());
        }
    }

    // Morax (388) uses Oni, Melchom and Itsumade on DS. Keep the Redux
    // unlock index, row order and output ID. The other recipes are unchanged.
    let from = records(unite, 4, 28, 26 * 28)? + 14 * 28;
    let to = records(recipes, 4, 28, 46 * 28)? + 14 * 28;
    let old = &unite[from..from + 28];
    let new = &mut recipes[to..to + 28];
    if old[2..6] != new[2..6]
        || old[6..8] != 88u16.to_le_bytes()
        || new[6..8] != 166u16.to_le_bytes()
        || old[8..] != new[8..]
        || old[26..28] != 388u16.to_le_bytes()
    {
        return Err("Mismatched Morax recipe".into());
    }

    new[6..8].copy_from_slice(&old[6..8]);
    Ok(())
}

// A Source's three fixed moves follow its item ID. Preserve the Redux
// inventory number, sort position and eligibility data for every skill.
// Horkos has one fixed move on DS, so copy its two empty slots as well.
fn source_skills(ds: &Cartridge, base: &[u8], game: &mut [u8]) -> Result<()> {
    let old = ds.file("Data/Camp/Unite/InheritTable.tbb")?;
    let old_base = ds.file("Data/Enemy/NKMBaseTable.tbb")?;
    let src = records(old, 1, 12, 490 * 12)?;
    let dst = records(game, 1, 12, 599 * 12)?;
    let a = records(old_base, 0, 100, 491 * 100)?;
    let b = records(base, 0, 104, 600 * 104)?;
    let original = records(old, 2, 6, 421 * 6)?;
    let current = records(game, 2, 6, 651 * 6)?;
    for (species, item, mapped) in [(133, 543u16, 647u16), (390, 800, 904)] {
        let start = src + (species - 1) * 12;
        let out = dst + (species - 1) * 12;
        let before = &old_base[a + species * 100..][..8];
        let after = &base[b + species * 104..][..8];
        if before[..2] != (species as u16).to_le_bytes()
            || before[..6] != after[..6]
            || before[6..] != item.to_le_bytes()
            || after[6..] != mapped.to_le_bytes()
            || before[6..] != old[start..start + 2]
            || after[6..] != game[out..out + 2]
        {
            return Err(format!("Unexpected Demon Source for species #{species}").into());
        }
        let moves = &old[start + 2..start + 8];
        for pair in moves.as_chunks::<2>().0 {
            let id = usize::from(u16::from_le_bytes(*pair));
            if id != 0
                && (id >= 421 || old[original + id * 6..][..6] != game[current + id * 6..][..6])
            {
                return Err(format!("Unexpected inherited skill #{id}").into());
            }
        }
        game[out + 2..out + 8].copy_from_slice(moves);
    }
    Ok(())
}

pub fn mount(ds: &Cartridge, path: &Path, data: &Path) -> Result<Arc<Donor>> {
    let game = Title::load(path)?;
    let encounter = super::romfs(&game, ENCOUNTERS)?;
    let mut skills = super::romfs(&game, SKILLS)?.to_vec();
    let mut sources = super::romfs(&game, SOURCES)?.to_vec();
    let mut recipes = super::romfs(&game, FUSION)?.to_vec();
    let mut enemies = super::romfs(&game, BASE)?.to_vec();
    if format!("{:x}", Sha256::digest(&enemies))
        != "9a7849dc1c1d48f8e5e273111252cbb28bca5be7017f0f05296c8ea933a55b48"
        || format!("{:x}", Sha256::digest(&sources))
            != "202e762823aa78e634b1ee00e17a9602aa18a9a8b45f4ca2848ebdcd6ec1de5a"
        || format!("{:x}", Sha256::digest(&recipes))
            != "f91d0f0b9b3e0115032a83e29051b995795c1fd22feed0d404a7fd4f0c644f87"
        || format!("{:x}", Sha256::digest(&skills))
            != "4c82eb448ca1825c83647d6545a9823fe44a50f9cb9107745d67656c5fe711f2"
        || format!("{:x}", Sha256::digest(encounter))
            != "d4c006ac66061d73f87530e5b3e8fce05c9175198fa9b6d4d950ba598fffe4e2"
    {
        return Err("Unsupported Redux battle data. Use the unmodified USA release".into());
    }
    skill_parameters(ds.file("Data/Skill/SkillData.tbb")?, &mut skills)?;
    battles(
        ds.file("Data/Enemy/NKMBaseTable.tbb")?,
        &mut enemies,
        ds.file("Data/Enemy/EncountData.tbb")?,
        encounter,
    )?;
    morax_recipe(ds, &enemies, &mut recipes)?;
    source_skills(ds, &enemies, &mut sources)?;
    let growth = ranks::translate(ds, &game, &mut sources)?;
    innate_skills(ds, &mut enemies, &skills)?;
    let old_enemies = ds.file("Data/Enemy/NKMBaseTable.tbb")?;
    affinity::translate(old_enemies, &mut enemies)?;
    search_exp(old_enemies, &mut enemies)?;
    // Mido maps this file read-only and rejects competing overrides. Drop
    // the temporary name once mapped. No persistent mod or game image edits.
    let mut file = tempfile::NamedTempFile::new_in(data)?;
    let gear = equipment::translate(
        &ds.packed("Data/Item/ItemTable.cmp")?,
        super::romfs(&game, equipment::TABLE)?.to_vec(),
    )?;
    let antlia = events::antlia(ds, super::romfs(&game, events::ANTLIA)?.to_vec())?;
    let bootes = events::bootes(ds, super::romfs(&game, events::BOOTES)?.to_vec())?;
    let mut pools = encounter.to_vec();
    encounter_weights(ds.file("Data/Enemy/EncountData.tbb")?, &mut pools)?;
    let scripts = ai::translate(ds, &game, &skills)?;
    let mut translated = story::translate(ds, &game)?;
    for path in ANTLIA_MAPS {
        let original = ds.file(&format!("Data/{path}"))?;
        verify_heal_spot(original, super::romfs(&game, path)?)?;
        translated.push((path, original.to_vec()));
    }
    let mut files = std::collections::BTreeMap::new();
    let mut offset = 0;
    for (path, bytes) in [
        (BASE, enemies.as_slice()),
        (ENCOUNTERS, pools.as_slice()),
        (SKILLS, skills.as_slice()),
        (FUSION, recipes.as_slice()),
        (SOURCES, sources.as_slice()),
        (ranks::GROWTH, growth.as_slice()),
        (equipment::TABLE, gear.as_slice()),
        (events::ANTLIA, antlia.as_slice()),
        (events::BOOTES, bootes.as_slice()),
    ]
    .into_iter()
    .chain(
        translated
            .iter()
            .map(|(path, bytes)| (*path, bytes.as_slice())),
    )
    .chain(
        scripts
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
    ) {
        file.write_all(bytes)?;
        files.insert(path.to_owned(), (offset, bytes.len() as u64));
        offset += bytes.len() as u64;
    }
    let image = Arc::new(RomImage::open(file.path())?);
    Ok(Arc::new(Donor { image, files }))
}

// Compare the mounted guest filesystem, including removed files. A user
// patch may replace an encounter or its script without touching the enemy
// table. Never silently combine a changed reference with a translated row.
pub fn verify_mount(system: &zakuro_core::System, donor: &Donor) -> Result<()> {
    let title = system.title.as_ref().ok_or("Missing game")?;
    verify_layer(title, donor)?;
    if system.cheats.iter().any(|c| c.enabled) {
        log::warn!("Enabled cheats can alter Classic preview rules and progression");
    }
    Ok(())
}

pub(crate) fn verify_layer(title: &Title, donor: &Donor) -> Result<()> {
    let layer = title
        .layered
        .as_ref()
        .ok_or("Classic rules failed to mount")?;
    let source = title.image().data();
    let mut header = [0; 40];
    if layer.read(source, 0, &mut header) != header.len() {
        return Err("Missing mounted RomFS".into());
    }
    let size = word(&header, 36)?;
    if size > 64 << 20 || size as u64 > layer.len() {
        return Err("Invalid mounted RomFS".into());
    }
    let mut data = vec![0; size];
    if layer.read(source, 0, &mut data) != size {
        return Err("Short mounted RomFS metadata".into());
    }
    let fs = zakuro_fs::RomFs::parse_level3(&data, 0)?;
    let check = |path: &str, base: &[u8]| -> Result<()> {
        let err = || format!("Mod conflicts with Classic preview at {path}");
        let entry = fs.lookup(path).map_err(|_| err())?;
        let mut bytes = vec![0; base.len()];
        if entry.data_size != bytes.len() as u64
            || layer.read(source, fs.file_data_offset(&entry), &mut bytes) != base.len()
            || bytes != base
        {
            return Err(err().into());
        }
        Ok(())
    };
    for (path, &(offset, len)) in &donor.files {
        let expected = donor
            .image
            .data()
            .get(usize::try_from(offset)?..)
            .and_then(|bytes| bytes.get(..usize::try_from(len).ok()?))
            .ok_or_else(|| format!("Invalid Classic data range at {path}"))?;
        check(path, expected)?;
    }
    for path in [
        ranks::PRICES,
        "Enemy/SK/sk_ASURA.bin",
        "Enemy/SK/sk_UROBOROS1.bin",
        "Battle/Event/BtlEvent25.bf",
        "Battle/Event/BtlEvent26.bf",
        "Battle/Event/BtlEvent06.bf",
        "Enemy/AI/ai_ORIAS.bf",
        "Enemy/SK/sk_ORIAS.bin",
        "Enemy/AI/ai_bifrons2.bf",
        "Enemy/SK/sk_bifrons2.bin",
        "Battle/Event/BtlEvent02.bf",
        "Event/DUN02_04F.bin",
        "Battle/Event/BtlEvent01.bf",
        "Event/ControlRoom02.bin",
    ]
    .into_iter()
    .chain(story::DEPENDENCIES.iter().copied())
    {
        check(path, super::romfs(title, path)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn mounted_script_and_external_skill_list_are_checked() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DEMONICA_TEST_DS")?,
        ))?;
        let path = std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing DEMONICA_TEST_REDUX")?;
        let dir = tempfile::tempdir()?;
        let donor = mount(&ds, Path::new(&path), dir.path())?;
        let mut game = Title::load(&path)?;
        let layer = |game: &Title| -> Result<_> {
            Ok(zakuro_fs::layered::Layered::with_donor(
                game.romfs.as_ref().ok_or("Missing RomFS")?,
                game.image().data(),
                dir.path(),
                Some(&donor),
            )?
            .map(Arc::new))
        };
        game.layered = layer(&game)?;
        verify_layer(&game, &donor)?;
        // Verify the individual rate in every floor and compare the entire
        // decoded map so unrelated cells or event markers cannot change.
        for (map, rate) in ANTLIA_MAPS.into_iter().zip([10857, 5557, 11221]) {
            let (offset, len) = donor.files[map];
            let mounted = &donor.image.data()[offset as usize..(offset + len) as usize];
            let mut expected = super::super::unpack(super::super::romfs(&game, map)?).unwrap();
            assert_eq!(expected[rate], 50);
            expected[rate] = 100;
            assert_eq!(super::super::unpack(mounted).unwrap(), expected);
        }
        // Read the mounted AI through the actual filesystem and compare
        // against a donor with one wrong script reference.
        let mut wrong = Donor {
            image: donor.image.clone(),
            files: donor.files.clone(),
        };
        wrong.files.get_mut("Enemy/AI/ai_UROBOROS1.bf").unwrap().0 += 1;
        assert!(verify_layer(&game, &wrong)
            .unwrap_err()
            .to_string()
            .contains("ai_UROBOROS1.bf"));
        wrong.files.get_mut("Enemy/AI/ai_UROBOROS1.bf").unwrap().0 = u64::MAX;
        assert!(verify_layer(&game, &wrong).is_err());
        let list = dir.path().join("romfs/Enemy/SK/sk_UROBOROS1.bin");
        std::fs::create_dir_all(list.parent().unwrap())?;
        std::fs::write(list, [0u8; 20])?;
        game.layered = layer(&game)?;
        assert!(verify_layer(&game, &donor)
            .unwrap_err()
            .to_string()
            .contains("sk_UROBOROS1.bin"));
        Ok(())
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_battles_match_selected_source_fields() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DEMONICA_TEST_DS")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing DEMONICA_TEST_REDUX")?,
        ))?;
        // Independently built by splicing only the documented fields. The
        // whole-file comparison protects the ordinary Orias (#252), reserved
        // bytes, native extensions and all other unrelated rows.
        let mut enemies = super::super::romfs(&game, BASE)?.to_vec();
        let mut skills = super::super::romfs(&game, SKILLS)?.to_vec();
        let encounters = super::super::romfs(&game, ENCOUNTERS)?;
        let old_enemies = ds.file("Data/Enemy/NKMBaseTable.tbb")?;
        let old_encounters = ds.file("Data/Enemy/EncountData.tbb")?;
        battles(old_enemies, &mut enemies, old_encounters, encounters)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&enemies)),
            "da9c40fe7ca8114912f6c8e9e02b4b5b963c8d44628b443215286a86db4cc2e5"
        );
        let mut pools = encounters.to_vec();
        encounter_weights(old_encounters, &mut pools)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&pools)),
            "d6555bf11d66c2bbda7206daf7d95df399a81b6f725594f4ee86b407afffa3dc"
        );
        let changes: Vec<_> = pools
            .iter()
            .zip(encounters)
            .enumerate()
            .filter_map(|(i, (a, b))| (a != b).then_some(i))
            .collect();
        assert_eq!(changes, [316, 320, 324, 418, 422, 426, 430, 454, 462, 568]);
        let mut wrong_group = encounters.to_vec();
        let group = records(encounters, 2, 24, 772 * 24)? + 12 * 24;
        wrong_group[group + 4] ^= 1;
        assert!(encounter_weights(old_encounters, &mut wrong_group).is_err());
        let old_skills = ds.file("Data/Skill/SkillData.tbb")?;
        skill_parameters(old_skills, &mut skills)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&skills)),
            "bacf4744a94aff2312b632bfb5f8bcdcaa92e754affbb9f6b36f726f5a3042e3"
        );
        let start = records(&skills, 0, 76, 650 * 76)?;
        let original = super::super::romfs(&game, SKILLS)?;
        for id in 234..=239 {
            let pos = start + (id - 1) * 76;
            let before = &original[pos..pos + 76];
            let after = &skills[pos..pos + 76];
            assert_eq!(&before[..44], &after[..44]);
            assert_eq!(before[44], 60);
            assert_eq!(after[44], if id == 236 { 60 } else { 75 });
            assert_eq!(&before[45..], &after[45..]);
        }
        let mut wrong_ailment = original.to_vec();
        wrong_ailment[start + (239 - 1) * 76 + 43] ^= 1;
        assert!(skill_parameters(old_skills, &mut wrong_ailment).is_err());
        let mut recipes = super::super::romfs(&game, FUSION)?.to_vec();
        let original = super::super::romfs(&game, SOURCES)?;
        let mut sources = original.to_vec();
        source_skills(&ds, &enemies, &mut sources)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&sources)),
            "a0cf1d589c476766aa1715e6b701ffddb5539897e66e524707f5bfc847035ee1"
        );
        let rows = records(original, 1, 12, 599 * 12)?;
        let ace = rows + 132 * 12;
        let horkos = rows + 389 * 12;
        assert_eq!(&sources[ace..ace + 8], &[135, 2, 59, 0, 12, 0, 158, 1]);
        assert_eq!(&sources[horkos..horkos + 8], &[136, 3, 160, 1, 0, 0, 0, 0]);
        assert_eq!(
            original
                .iter()
                .zip(&sources)
                .filter(|(a, b)| a != b)
                .count(),
            3
        );
        let mut graded = sources.clone();
        let growth = ranks::translate(&ds, &game, &mut graded)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&graded)),
            "252115f766f8b8f370567fd06810813dd324a15b82959eb0c61df11bf87b06d4"
        );
        assert_eq!(growth, ds.packed("Data/Nkm/GrowEventTable.cmp")?);
        let mut wrong = sources.clone();
        wrong[records(original, 2, 6, 651 * 6)? + 395 * 6 + 4] ^= 64;
        assert!(ranks::translate(&ds, &game, &mut wrong).is_err());
        sources[horkos] ^= 1;
        assert!(source_skills(&ds, &enemies, &mut sources).is_err());
        let mut wrong_skill = original.to_vec();
        let eligibility = records(original, 2, 6, 651 * 6)?;
        wrong_skill[eligibility + 414 * 6 + 3] ^= 1;
        assert!(source_skills(&ds, &enemies, &mut wrong_skill).is_err());

        morax_recipe(&ds, &enemies, &mut recipes)?;
        innate_skills(&ds, &mut enemies, &skills)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&recipes)),
            "f00aa70650a2dc050d370ac5d7ee4139a9484ac64c91b38affadb94fd0dc4565"
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(&enemies)),
            "b2c2195c03cdc342746413d7559c0d515ddf5fe53f10bdf07e25e605299b5950"
        );
        affinity::translate(old_enemies, &mut enemies)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&enemies)),
            "fa6c4f4f99c36e718928e9cea94427a490d87eaa8a4012d0f0240a2a00806b62"
        );
        let before = enemies.clone();
        search_exp(old_enemies, &mut enemies)?;
        assert_eq!(
            format!("{:x}", Sha256::digest(&enemies)),
            "158a77cf7f183ec4fcf4136f051dd322fa779f0705988476c6a6dfc99a1b3068"
        );
        let table = records(&before, 1, 136, 600 * 136)?;
        let mut changes = 0;
        for id in 0..600 {
            let pos = table + id * 136;
            let a = &before[pos..pos + 136];
            let b = &enemies[pos..pos + 136];
            if a != b {
                changes += 1;
                assert_eq!(a[..92], b[..92]);
                assert_ne!(word(a, 92)?, 0);
                assert_eq!(word(b, 92)?, 0);
                assert_eq!(a[96..], b[96..]);
            }
        }
        assert_eq!(changes, 21);
        let kin = table + 357 * 136;
        let balor = table + 295 * 136;
        assert_eq!(word(&before, kin + 92)?, 9728);
        assert_eq!(word(&enemies, kin + 92)?, 0);
        assert_eq!(word(&enemies, kin + 96)?, 495);
        assert_eq!(word(&enemies, balor + 92)?, 8902);
        assert_eq!(word(&enemies, table + 79 * 136 + 92)?, 13623);
        // Use the shipped formations. Kinmamon can appear alone or
        // alongside Balor. Neither party should lose any Macca.
        let groups = records(encounters, 2, 24, 772 * 24)?;
        let payout = |data: &[u8], group: usize| -> Result<(usize, usize)> {
            let start = groups + group * 24 + 4;
            let mut rewards = (0, 0);
            for slot in encounters[start..start + 12].as_chunks::<2>().0 {
                let id = usize::from(u16::from_le_bytes(*slot));
                if id != 0 {
                    let at = table + id * 136;
                    rewards.0 += word(data, at + 92)?;
                    rewards.1 += word(data, at + 96)?;
                }
            }
            Ok(rewards)
        };
        assert_eq!(payout(&before, 586)?, (9728, 495));
        assert_eq!(payout(&enemies, 586)?, (0, 495));
        assert_eq!(payout(&before, 556)?, (18630, 730));
        assert_eq!(payout(&enemies, 556)?, (8902, 730));
        let mut wrong = before;
        wrong[kin + 112] ^= 1;
        assert!(search_exp(old_enemies, &mut wrong).is_err());
        let scripts = ai::translate(&ds, &game, &skills)?;
        assert_eq!(scripts.len(), 18);
        let unmodified = super::super::romfs(&game, SKILLS)?;
        let start = records(&skills, 0, 76, 650 * 76)?;
        for (spell, free, cost, power) in [(39, 640, 60, 400u16), (40, 641, 70, 450)] {
            let at = start + (spell - 1) * 76;
            let other = start + (free - 1) * 76;
            assert_eq!(skills[at + 34], cost);
            assert_eq!(skills[at + 40..at + 42], power.to_le_bytes());
            assert_eq!(skills[other + 34], 0);
            assert_eq!(skills[other..other + 76], unmodified[other..other + 76]);
            assert_eq!(skills[at + 35..at + 64], skills[other + 35..other + 64]);
            let mut wrong = skills.clone();
            wrong[at + 34] = 0;
            assert!(ai::translate(&ds, &game, &wrong).is_err());
        }
        for (path, bytes) in &scripts {
            assert_eq!(bytes, ds.file(&format!("Data/{path}"))?);
            assert_ne!(bytes, super::super::romfs(&game, path)?);
        }
        let mut wrong_spell = skills.clone();
        wrong_spell[start + (130 - 1) * 76 + 32] ^= 1;
        assert!(ai::translate(&ds, &game, &wrong_spell).is_err());
        let mut changed = skills.clone();
        let i = records(&changed, 1, 44, 150 * 44)? + (396 - 351) * 44 + 32;
        changed[i] ^= 1;
        assert!(innate_skills(&ds, &mut enemies, &changed).is_err());
        let mut changed = encounters.to_vec();
        let i = records(encounters, 3, 52, 145 * 56)? + 15 * 56 + 44;
        changed[i..i + 2].copy_from_slice(&419u16.to_le_bytes());
        assert!(battles(old_enemies, &mut enemies, old_encounters, &changed).is_err());
        let i = records(&skills, 0, 76, 650 * 76)? + 6 * 76 + 35;
        skills[i] ^= 1;
        assert!(skill_parameters(old_skills, &mut skills).is_err());
        Ok(())
    }
}
