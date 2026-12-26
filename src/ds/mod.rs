//! Only read data files from the verified US cartridge. No DS code or saves.
use mido::Result;
use sha2::{Digest, Sha256};
use std::path::Path;
use zakuro_fs::RomImage;

const USA: &str = "f4709745c10fca7024bd34dec4c0c6251a29088037aad596c8d52b63409a49ab";

pub struct Cartridge(RomImage);

impl Cartridge {
    pub fn open(path: &Path) -> Result<Self> {
        let image = RomImage::open(path)
            .map_err(|e| format!("Cannot read --ds {} ({e})", path.display()))?;
        if image.data().get(12..16) != Some(b"BMTE") {
            return Err("Expected Strange Journey (USA, BMTE) for --ds".into());
        }
        if image.len() != 128 << 20 || format!("{:x}", Sha256::digest(image.data())) != USA {
            return Err(
                "Unsupported or incomplete BMTE image. Use the original untrimmed US .nds".into(),
            );
        }
        println!("ds=BMTE sha256={USA}");
        Ok(Self(image))
    }

    pub fn file(&self, path: &str) -> Result<&[u8]> {
        nitro(self.0.data(), path)
            .ok_or_else(|| format!("Missing or invalid DS file {path}").into())
    }

    fn packed(&self, path: &str) -> Result<Vec<u8>> {
        unpack(self.file(path)?).ok_or_else(|| format!("Invalid DS stream in {path}").into())
    }
}

// Nitro uses LZ10 and RLE30. Redux actor sheets use LZ11. The 24-bit
// decoded size excludes the four-byte header in these streams.
fn unpack(src: &[u8]) -> Option<Vec<u8>> {
    let (&kind, _) = src.split_first()?;
    let size = (u32::from_le_bytes(src.get(..4)?.try_into().ok()?) >> 8) as usize;
    if !matches!(kind, 0x10 | 0x11 | 0x30) || size == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    let mut stream = src[4..].iter().copied();
    while out.len() < size {
        let tag = stream.next()?;
        if kind == 0x30 {
            if tag < 128 {
                for _ in 0..=tag {
                    out.push(stream.next()?);
                }
            } else {
                out.resize(out.len() + usize::from(tag) - 125, stream.next()?);
            }
        } else {
            for bit in (0..8).rev() {
                if out.len() >= size {
                    break;
                }
                let hi = stream.next()?;
                if tag & (1 << bit) == 0 {
                    out.push(hi);
                } else {
                    let mut pair = usize::from(u16::from_be_bytes([hi, stream.next()?]));
                    let count = match (kind, hi >> 4) {
                        (0x10, n) => 3 + usize::from(n),
                        (0x11, 0) => {
                            pair = (pair << 8) | usize::from(stream.next()?);
                            17 + (pair >> 12)
                        }
                        (0x11, 1) => {
                            let low = u16::from_be_bytes([stream.next()?, stream.next()?]);
                            pair = ((pair & 0xfff) << 16) | usize::from(low);
                            273 + (pair >> 12)
                        }
                        (_, n) => 1 + usize::from(n),
                    };
                    if count > size - out.len() {
                        return None;
                    }
                    let distance = 1 + (pair & 0xfff);
                    // Back-references may overlap their own output.
                    for _ in 0..count {
                        out.push(out[out.len().checked_sub(distance)?]);
                    }
                }
            }
        }
    }
    (out.len() == size).then_some(out)
}

// Follow just the requested NitroFS components. File IDs increment for files
// only. Directory IDs index the main table with their low twelve bits.
fn nitro<'a>(rom: &'a [u8], path: &str) -> Option<&'a [u8]> {
    let word = |b: &[u8], i| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let table = |i| {
        let start = word(rom, i)?;
        rom.get(start..start.checked_add(word(rom, i + 4)?)?)
    };
    let names = table(0x40)?;
    let files = table(0x48)?;
    let mut dir = 0;
    let mut parts = path.split('/').peekable();
    'path: while let Some(part) = parts.next() {
        let mut entries = names.get(word(names, dir)?..)?;
        let mut id = u16::from_le_bytes(names.get(dir + 4..dir + 6)?.try_into().ok()?) as usize;
        while let Some((&tag, rest)) = entries.split_first() {
            if tag == 0 {
                return None;
            }
            let (name, next) = rest.split_at_checked(usize::from(tag & 127))?;
            entries = next;
            if tag & 128 != 0 {
                let (index, rest) = entries.split_at_checked(2)?;
                entries = rest;
                if name == part.as_bytes() {
                    dir = usize::from(u16::from_le_bytes(index.try_into().ok()?) & 4095) * 8;
                    continue 'path;
                }
            } else {
                if name == part.as_bytes() && parts.peek().is_none() {
                    return rom.get(word(files, id * 8)?..word(files, id * 8 + 4)?);
                }
                id += 1;
            }
        }
        return None;
    }
    None
}

pub mod art;
pub mod capacity;
mod events;
pub mod rules;
mod story;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn translated_events_match_independent_replays() -> Result<()> {
        let ds = Cartridge::open(Path::new(
            &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DEMONICA_TEST_DS")?,
        ))?;
        let game = zakuro_fs::Title::load(Path::new(
            &std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing DEMONICA_TEST_REDUX")?,
        ))?;
        let a = events::antlia(&ds, romfs(&game, events::ANTLIA)?.to_vec())?;
        let b = events::bootes(&ds, romfs(&game, events::BOOTES)?.to_vec())?;
        assert_eq!(
            format!("{:x}", Sha256::digest(a)),
            "b6e81d109c68f4a9a6c3ea89a374b66afee5890291a40132a533418b422dd42c"
        );
        assert_eq!(
            format!("{:x}", Sha256::digest(b)),
            "71e021f222027f40243e5f4087623c678d5e55c507dfc9cef3fa7459d0bfbfb7"
        );
        Ok(())
    }
    #[test]
    fn cartridge_streams_reject_truncation_and_invalid_runs() {
        let lz = [0x10, 8, 0, 0, 0x20, b'a', b'b', 0x30, 1];
        assert_eq!(unpack(&lz).unwrap(), b"abababab");
        let rle = [0x30, 6, 0, 0, 1, b'a', b'b', 129, b'c'];
        assert_eq!(unpack(&rle).unwrap(), b"abcccc");
        for mut src in [lz, rle] {
            for n in 0..src.len() {
                assert!(unpack(&src[..n]).is_none());
            }
            src[1] -= 1;
            assert!(unpack(&src).is_none());
        }
        assert!(unpack(&[0x10, 3, 0, 0, 0x80, 0, 0]).is_none());
        for (len, token) in [
            (3u32, &[0x20, 0][..]),
            (17, &[0, 0, 0]),
            (273, &[0x10, 0, 0, 0]),
        ] {
            let mut src = ((len + 1) << 8 | 0x11).to_le_bytes().to_vec();
            src.extend([0x40, b'x']);
            src.extend(token);
            assert_eq!(unpack(&src).unwrap(), vec![b'x'; len as usize + 1]);
            src.pop();
            assert!(unpack(&src).is_none());
        }
        assert!(unpack(&[0x11, 1, 0, 0, 0x80, 0x20, 0]).is_none());
    }
}

fn romfs<'a>(game: &'a zakuro_fs::Title, name: &str) -> Result<&'a [u8]> {
    let file = game
        .romfs
        .as_ref()
        .ok_or("Missing Redux RomFS")?
        .lookup(name)?;
    game.read_romfs(&file, 0, file.data_size.try_into()?)
        .ok_or_else(|| format!("Incomplete Redux file {name}").into())
}
