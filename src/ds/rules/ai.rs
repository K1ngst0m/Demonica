//! Only change immediate skill IDs where the two scripts otherwise match.
//! A skill can appear in both a condition and the following action.
use super::{records, Cartridge, Result, Title, BASE};
use crate::ds::romfs;

fn replace(data: &mut [u8], at: usize, from: u16, to: u16) -> Result<()> {
    let value = data.get_mut(at..at + 2).ok_or("Short enemy skill record")?;
    if value != from.to_le_bytes() {
        return Err("Unexpected enemy skill reference".into());
    }
    value.copy_from_slice(&to.to_le_bytes());
    Ok(())
}

fn script(
    old: &[u8],
    mut current: Vec<u8>,
    offsets: &[usize],
    from: u16,
    to: u16,
) -> Result<Vec<u8>> {
    for &at in offsets {
        // PUSHIS skill, COMM 257 (action) or 311 (action check).
        if current.get(at - 2..at) != Some(&29u16.to_le_bytes())
            || !matches!(current.get(at + 2..at + 6), Some([8, 0, 1 | 55, 1]))
        {
            return Err("Unexpected enemy skill instruction".into());
        }
        replace(&mut current, at, from, to)?;
    }
    if current != old {
        return Err("Enemy script differs outside the selected skill calls".into());
    }
    Ok(current)
}

pub(super) fn translate(
    ds: &Cartridge,
    game: &Title,
    skills: &[u8],
) -> Result<Vec<(String, Vec<u8>)>> {
    let old = ds.file("Data/Enemy/NKMBaseTable.tbb")?;
    let base = romfs(game, BASE)?;
    let a = records(old, 1, 128, 491 * 128)?;
    let b = records(base, 1, 136, 600 * 136)?;
    let moves = ds.file("Data/Skill/SkillData.tbb")?;
    let src = records(moves, 0, 64, 350 * 64)?;
    let dst = records(skills, 0, 76, 650 * 76)?;
    let mut files = Vec::new();
    for (id, key, from, to, offsets, slot) in [
        (404, "UROBOROS1", 125, 130u16, &[1070][..], None),
        (403, "ASURA", 142, 143, &[1618, 1746], None),
        (73, "SAMAEL", 39, 38, &[626], Some(8)),
        (291, "TZITZIMITL", 39, 38, &[478], Some(6)),
        (378, "EV_SHOKUIN", 38, 37, &[878], Some(8)),
        (488, "ES_BLACKRIDER", 39, 38, &[1734, 1758], Some(8)),
        // These four use the normal DS spells instead of the free
        // enemy variants. Keep 640/641 intact for other scripts.
        (490, "ES_TRUMPETER", 640, 39, &[2490, 2518], Some(8)),
        (179, "MOT", 640, 39, &[642], Some(6)),
        (484, "M_ALILAT", 640, 39, &[822, 2234], Some(6)),
        (482, "M_SERAPH", 641, 40, &[1702, 1770], Some(8)),
    ] {
        let x = &old[a + id * 128..][..128];
        let y = &base[b + id * 136..][..136];
        let i = usize::from(to - 1);
        let skill = &moves[src + i * 64..][..64];
        if x[..2] != (id as u16).to_le_bytes()
            || x[..3] != y[..3]
            || x[108..128].split(|v| *v == 0).next() != Some(key.as_bytes())
            || y[112..132] != x[108..128]
            || skill[32..34] != to.to_le_bytes()
            || skill != &skills[dst + i * 76..][..64]
        {
            return Err(format!("Mismatched enemy or skill data for {key}").into());
        }

        let ai = format!("Enemy/AI/ai_{key}.bf");
        let code = script(
            ds.file(&format!("Data/{ai}"))?,
            romfs(game, &ai)?.to_vec(),
            offsets,
            from,
            to,
        )?;
        files.push((ai, code));

        let path = format!("Enemy/SK/sk_{key}.bin");
        let mut list = romfs(game, &path)?.to_vec();
        if let Some(at) = slot {
            replace(&mut list, at, from, to)?;
        }
        if list != ds.file(&format!("Data/{path}"))? {
            return Err(format!("Mismatched skill list for {key}").into());
        }
        if slot.is_some() {
            files.push((path, list));
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_changed_branches_and_incomplete_skill_updates() {
        let code = vec![29, 0, 39, 0, 8, 0, 55, 1, 29, 0, 39, 0, 8, 0, 1, 1];
        let mut old = code.clone();
        old[2] = 38;
        old[10] = 38;
        assert_eq!(script(&old, code.clone(), &[2, 10], 39, 38).unwrap(), old);
        assert!(script(&old, code.clone(), &[10], 39, 38).is_err());
        let mut changed = code;
        changed[6] = 0;
        old[6] = 0;
        assert!(script(&old, changed, &[2, 10], 39, 38).is_err());
    }
}
