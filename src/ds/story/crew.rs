//! The first two optional MK Gun treatments both expire at the debrief.
//! Their individual flags suppress the reward on a second visit.
use super::{disable, romfs, trigger, verify, Cartridge, Result, Title};

struct Patient {
    path: &'static str,
    source: &'static str,
    ds_sha: &'static str,
    redux_sha: &'static str,
    row: usize,
    name: &'static str,
    xy: [u8; 2],
    treated: u32,
}

const PATIENTS: [Patient; 2] = [
    Patient {
        path: "Event/DUN04_01F.bin",
        source: "Data/Event/DUN04_01F.cmp",
        ds_sha: "350e862e2c8db25472f93d1440dba74bc5249ea9bfb1786b52110228275e38d2",
        redux_sha: "bd38e64312a45a382e3109b15ce2bd22177c5a436642ba4eaead4829c29aa494",
        row: 10,
        name: "CREW_NPC_B",
        xy: [1, 25],
        treated: 0x9c,
    },
    Patient {
        path: "Event/DUN04_02F.bin",
        source: "Data/Event/DUN04_02F.cmp",
        ds_sha: "f6c14797219c490f1d7c7035f569a6a8b5b59e12aab36ea8336a0da41f6c1aba",
        redux_sha: "23dc9c6c7a39358c63947933a376fd1378ebf92ddc0781604483bfdb4d166b6d",
        row: 5,
        name: "CREW_NPC_C",
        xy: [21, 17],
        treated: 0x9d,
    },
];

impl Patient {
    fn restore(&self, old: &[u8], mut file: Vec<u8>) -> Result<Vec<u8>> {
        verify(old, self.ds_sha)?;
        verify(&file, self.redux_sha)?;
        let original = trigger(old, self.row, self.name, self.xy, u32::MAX, 0x491)?;
        let first = trigger(&file, self.row, self.name, self.xy, u32::MAX, self.treated)?;
        let revisit = trigger(&file, self.row + 1, self.name, self.xy, self.treated, 0x491)?;
        // Redux added an infected variant without the 491 cutoff. Its
        // other row still uses the original DS actor and procedure.
        let ds = &old[original];
        let native = &file[revisit];
        if ds[..12] != native[..12] || ds[16..] != native[16..] {
            return Err("Unexpected Delphinus crew variant".into());
        }
        file[first].copy_from_slice(ds);
        disable(
            &mut file,
            self.row + 1,
            self.name,
            self.xy,
            self.treated,
            0x491,
        )?;
        Ok(file)
    }
}

pub(super) fn translate(ds: &Cartridge, game: &Title) -> Result<Vec<(&'static str, Vec<u8>)>> {
    PATIENTS
        .iter()
        .map(|p| {
            let old = ds.packed(p.source)?;
            Ok((p.path, p.restore(&old, romfs(game, p.path)?.to_vec())?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds::story::flow;
    use std::path::Path;

    #[test]
    fn reject_changed_crew() {
        for p in PATIENTS {
            assert!(p.restore(&[], vec![]).is_err());
        }
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_crew_expires_without_altering_rewards() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS test image")?,
        ))?;
        let game = Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux test image")?,
        ))?;
        let expected = [
            "9071399271056f18dfe5fa7699a7c15e27315e9d72b4012e232a1be2187aa51a",
            "0adcbc812cbacd2d4a65be4f2f740c3f27f1029b7992a551404ee1940e6818b1",
        ];
        for (p, digest) in PATIENTS.iter().zip(expected) {
            let old = ds.packed(p.source)?;
            let raw = romfs(&game, p.path)?;
            let file = p.restore(&old, raw.to_vec())?;
            verify(&file, digest)?;
            trigger(&file, p.row, p.name, p.xy, u32::MAX, 0x491)?;
            trigger(&file, p.row + 1, p.name, p.xy, p.treated, p.treated)?;
            assert_eq!(&file[flow(&file)?..], &raw[flow(raw)?..]);
            assert!(p.restore(&old, file).is_err());
        }
        Ok(())
    }
}
