//! Skill rank affects fusion order, Source bonus weights, Compendium
//! prices and skill changes. Restore the rank and mutation tables together.
use super::{records, Cartridge, Digest, Result, Sha256, Title};
use crate::ds::romfs;

pub(super) const GROWTH: &str = "Nkm/GrowEventTable.tbb";
pub(super) const PRICES: &str = "Camp/BibleTable.tbb";

pub(super) fn translate(ds: &Cartridge, game: &Title, sources: &mut [u8]) -> Result<Vec<u8>> {
    let old = ds.file("Data/Camp/Unite/InheritTable.tbb")?;
    let start = records(old, 2, 6, 421 * 6)?;
    let dest = records(sources, 2, 6, 651 * 6)?;
    let original = &old[start..start + 421 * 6];
    let target = &mut sources[dest..dest + 651 * 6];
    // The guest scans all 651 entries. Keep the extension's IDs but
    // reject any extra eligible skill or changed classification.
    for id in [38, 39, 40, 41, 107, 340, 341, 342, 380, 395] {
        target[id * 6 + 3] = original[id * 6 + 3];
    }
    if !target.starts_with(original)
        || target[original.len()..]
            .chunks_exact(6)
            .any(|row| row[2..] != [0; 4])
        || ds.file("Data/Camp/BibleTable.tbb")? != romfs(game, PRICES)?
    {
        return Err("Unexpected Classic skill pool or Compendium prices".into());
    }

    // Redux has no eligible rank 14 targets and a -2 fallback for that
    // rank. The DS adds three targets and keeps rank 14 at every phase.
    let growth = ds.packed("Data/Nkm/GrowEventTable.cmp")?;
    let base = romfs(game, GROWTH)?;
    if format!("{:x}", Sha256::digest(base))
        != "e3736bd4eabb0dea5931cc14312bc14906a0b964338bf1fe029e500f8b7b12cc"
    {
        return Err("Unsupported Redux skill change table".into());
    }
    let offset = records(&growth, 0, 16, 20 * 16)?;
    if growth[..offset + 12 * 16] != base[..offset + 12 * 16]
        || growth[offset + 14 * 16..] != base[offset + 14 * 16..]
    {
        return Err("Unexpected Classic skill change layout".into());
    }
    Ok(growth)
}
