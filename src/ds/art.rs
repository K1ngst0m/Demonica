//! Swap draw-time textures only. Keep Redux animation, input, the original
//! game assets and the user's texture directory untouched.
use super::{romfs, Cartridge};
use crate::{
    options::Options,
    packs::{
        self,
        textures::{Entry, Library, Live},
    },
};
use mido::Result;
use std::{collections::BTreeMap, fs, path::Path, str::FromStr, sync::Arc};
use tempfile::TempDir;
use zakuro_fs::Title;
use zakuro_gpu::{
    pack::{texture_id, Pack},
    Gpu,
};

mod actors;
mod enemies;
mod icons;
mod radio;
mod status;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Art {
    #[default]
    Redux,
    Ds,
}
impl FromStr for Art {
    type Err = &'static str;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        match s {
            "redux" => Ok(Self::Redux),
            "ds" => Ok(Self::Ds),
            _ => Err("Use --art redux or ds"),
        }
    }
}

fn word(b: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

// All eight-bit GFNT artwork here reserves palette index zero for transparency.
fn palette(colors: &[u8]) -> [[u8; 4]; 256] {
    let mut palette = [[0; 4]; 256];
    for (rgba, color) in palette.iter_mut().zip(colors.chunks_exact(2)).skip(1) {
        let rgb = u16::from_le_bytes([color[0], color[1]]);
        let channel = |shift: u32| {
            let x = ((rgb >> shift) & 31) as u8;
            (x << 3) | (x >> 2)
        };
        *rgba = [channel(0), channel(5), channel(10), 255];
    }
    palette
}

// Anchor on the character, preserving the DS portrait proportions at
// 240 high. A 4x sheet makes the 5:4 scale exact, including at high DPI.
// The unused lower 64 DS rows must never enter the visible picture.
fn portrait(g: &[u8], source: usize, width: u32, center: u32) -> zakuro_core::Screen {
    let palette = palette(&g[28 + source * 256..]);
    let pitch = width as usize * 4;
    let left = center as usize * 4 - source * 5 / 2;
    let mut pixels = vec![0; pitch * 1024 * 4];
    for (y, row) in g[28..28 + source * 192].chunks_exact(source).enumerate() {
        let start = ((32 + y * 5) * pitch + left) * 4;
        for (pixel, &idx) in pixels[start..].chunks_exact_mut(20).zip(row) {
            for texel in pixel.chunks_exact_mut(4) {
                texel.copy_from_slice(&palette[idx as usize]);
            }
        }
        for line in 1..5 {
            pixels.copy_within(start..start + source * 20, start + line * pitch * 4);
        }
    }
    (pixels.into(), width * 4, 1024)
}

fn make(ds: &Cartridge, game: &Title, dir: &Path) -> Result<()> {
    let mut files = BTreeMap::new();
    // Same costume only. Distinct Redux outfits and characters without
    // a match keep their complete original art. DS has one face per pose.
    for (id, folder, expressions, width, center) in [
        (601, "goa", 4, 256, 135),
        (611, "goa", 4, 256, 148),
        (681, "goa", 4, 256, 138),
        (602, "jimenez", 12, 256, 118),
        (612, "jimenez", 5, 512, 158),
        (682, "jimenez", 8, 256, 121),
        (603, "zelenin", 11, 256, 164),
        (613, "zelenin", 6, 256, 168),
        (683, "zelenin", 10, 256, 159),
        (608, "lucifer", 4, 256, 143),
        (635, "common", 4, 512, 269),
        (641, "common", 1, 256, 140),
    ] {
        let g = ds.packed(&format!("Data/Tex/Event/BUST/chb{id}.cmp"))?;
        let source = match word(&g, 16) {
            Some(4) => 128,
            Some(5) => 256,
            _ => return Err(format!("Invalid DS portrait width for {id}").into()),
        };
        if g.len() != 28 + source * 256 + 512
            || !g.starts_with(b"GFNT")
            || word(&g, 4) != Some(g.len() as u32)
            || word(&g, 12) != Some(4)
            || center as usize * 4 < source * 5 / 2
            || center as usize * 4 + source * 5 / 2 > width as usize * 4
            || word(&g, 20) != Some(5)
        {
            return Err(format!("Invalid DS portrait {id}").into());
        }
        let name = format!("bust{id}.png");
        crate::save(&dir.join(&name), &portrait(&g, source, width, center))?;
        for expression in 1..=expressions {
            let path = format!("Tex/stex/bustup/{folder}/chb{id}_{expression:02}.stex");
            let sheet = romfs(game, &path)?;
            if !sheet.starts_with(b"STEX")
                || word(sheet, 12) != Some(width)
                || word(sheet, 16) != Some(256)
                || word(sheet, 20) != Some(0x1401)
                || word(sheet, 24) != Some(0x6752)
                || word(sheet, 28) != Some(width * 256 * 4)
                || word(sheet, 32) != Some(128)
                || sheet.len() != 128 + width as usize * 256 * 4
            {
                return Err(format!("Unsupported Redux portrait {path}").into());
            }
            // Mido hashes the raw PICA base level, excluding the STEX header.
            let hash = texture_id(&sheet[128..]);
            if files
                .insert(hash, name.clone())
                .is_some_and(|old| old != name)
            {
                return Err("Ambiguous DS portrait mapping".into());
            }
            log::debug!("DS portrait {path} key={hash:016X}");
        }
    }
    let poses = files.len();
    radio::mount(ds, game, dir, &mut files)?;
    let calls = files.len() - poses;
    actors::mount(ds, game, dir, &mut files)?;
    let actors = files.len() - poses - calls;
    icons::mount(ds, game, dir, &mut files)?;
    let icons = files.len() - poses - calls - actors;
    enemies::mount(ds, game, dir, &mut files)?;
    let battles = files.len() - poses - calls - actors - icons;
    status::mount(ds, game, dir, &mut files)?;
    let status = files.len() - poses - calls - actors - icons - battles;
    let entries = files
        .iter()
        .map(|(key, name)| format!(r#""{key:016X}":"{name}""#))
        .collect::<Vec<_>>();
    fs::write(
        dir.join("pack.json"),
        format!(r#"{{"textures":{{{}}}}}"#, entries.join(",")),
    )?;
    println!(
        "ds_portrait_keys={poses} ds_icon_keys={icons} ds_radio_keys={calls} ds_actor_keys={actors} ds_battle_keys={battles} ds_status_keys={status} fallback=redux"
    );
    Ok(())
}

// Resolve mounts at startup or on installation. F7 and F8 can be pressed while a game
// is saving. They must never rescan a removed directory or end the session.
pub struct Artwork {
    files: Option<TempDir>,
    original: Option<Arc<Pack>>,
    portraits: Option<Arc<Pack>>,
    combined: Option<Arc<Pack>>,
    art: Art,
    allow_software: bool,
    mods: bool,
    noto: bool,
    live: [Live; 2],
}

impl Artwork {
    pub fn hd_labels(&self) -> bool {
        self.mods && self.noto
    }
    pub fn current(&self) -> Art {
        self.art
    }
    pub fn can_switch(&self) -> bool {
        self.portraits.is_some()
    }
    pub fn open(o: &Options, game: &crate::setup::Game, data: &Path) -> Result<Self> {
        let root = o.preferences_dir()?;
        let library = if packs::managed(o) && !o.safe_mode {
            Library::read(&root).unwrap_or_else(|e| {
                log::warn!("Unable to read texture library: {e}");
                Library::default()
            })
        } else {
            Library::default()
        };
        let entry = library
            .packs
            .iter()
            .find(|e| e.enabled && e.selected() != 0);
        let mut files = None;
        let mut portraits = None;
        if let Some(cart) = game
            .ds
            .as_ref()
            .filter(|_| !o.console && (!o.headless || o.art == Art::Ds))
        {
            let dir = tempfile::tempdir_in(data)?;
            make(cart, &Title::load(&game.path)?, dir.path())?;
            let open = || Pack::open(dir.path()).ok_or("Cannot read DS artwork");
            portraits = Some(Arc::new(open()?));
            files = Some(dir);
        }
        let mut art = Self {
            files,
            original: None,
            portraits,
            combined: None,
            art: o.art,
            allow_software: packs::managed(o),
            mods: false,
            noto: false,
            live: Default::default(),
        };
        if let Some(path) = o.textures.as_ref() {
            art.load(None, path, || Pack::open(path))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        } else if let Some(e) = entry {
            if let Err(err) = art.load(Some(e), &root, || e.open_with(&root, None)) {
                log::warn!("Cannot mount {}: {err}", e.name);
            }
        }
        Ok(art)
    }

    fn load(
        &mut self,
        entry: Option<&Entry>,
        root: &Path,
        open: impl Fn() -> Option<Pack>,
    ) -> Result<()> {
        let pack = Arc::new(open().ok_or("No usable replacement textures")?);
        let combined = if let Some(ds) = &self.files {
            let mut both = Pack::open(ds.path()).ok_or("Cannot read DS artwork")?;
            both.overlay(open().ok_or("Cannot reopen texture pack")?);
            Some(Arc::new(both))
        } else {
            None
        };
        let mut live = [Live::default(), Live::default()];
        live[0].bind(root, entry, &pack);
        if let Some(both) = &combined {
            live[1].bind(root, entry, both);
        }
        let base = entry.map_or_else(|| root.to_owned(), |e| e.folder(root));
        self.noto = pack.counts_in(&base.join(crate::hd_font::SHEET)).0 != 0;
        self.live = live;
        self.original = Some(pack);
        self.combined = combined;
        self.mods = true;
        Ok(())
    }

    pub fn pack_status(&self) -> &'static str {
        if self.mods {
            "Active"
        } else if self.original.is_some() {
            "Paused"
        } else {
            "Off"
        }
    }

    pub fn counts(&self, entry: &Entry) -> Option<(usize, usize)> {
        if !self.mods {
            return None;
        }
        self.live[usize::from(self.art == Art::Ds)].counts(entry)
    }

    pub fn reload(&mut self, root: &Path, entry: Option<&Entry>, gpu: &mut Gpu) -> Result<()> {
        if let Some(e) = entry.filter(|e| e.selected() != 0) {
            if !gpu.draws_on_gpu() {
                return Err("Texture packs need Vulkan".into());
            }
            self.load(Some(e), root, || e.open_with(root, None))?;
        } else {
            self.original = None;
            self.combined = None;
            self.mods = false;
            self.live = Default::default();
        }
        self.apply(gpu)
    }

    fn selected(&self) -> Option<Arc<Pack>> {
        match (self.art, self.mods) {
            (Art::Redux, false) => None,
            (Art::Redux, true) => self.original.clone(),
            (Art::Ds, false) => self.portraits.clone(),
            (Art::Ds, true) => self.combined.clone(),
        }
    }

    pub fn apply(&mut self, gpu: &mut Gpu) -> Result<()> {
        // Startup recovery can land on a software renderer after the
        // artwork preference has been loaded. Let players reach settings
        // without rewriting that preference or changing their campaign.
        if self.allow_software && self.art == Art::Ds && !gpu.draws_on_gpu() {
            self.art = Art::Redux;
            self.mods = false;
            log::warn!(
                "Vulkan unavailable. Using Redux artwork without texture replacements for this session. Campaign and saved artwork settings are unchanged."
            );
        }
        let pack = self.selected();
        let requested = pack.is_some();
        if !gpu.set_texture_pack(pack) && requested {
            return Err(
                "DS artwork and replacement textures need a working Vulkan renderer".into(),
            );
        }
        println!("art={:?} replacement_textures={}", self.art, self.mods);
        Ok(())
    }

    pub fn switch(&mut self, gpu: &mut Gpu, art: bool, mods: bool) -> Result<()> {
        if !gpu.draws_on_gpu() {
            return Ok(());
        }
        let art = art && self.portraits.is_some();
        let mods = mods && self.original.is_some();
        if art {
            self.art = if self.art == Art::Ds {
                Art::Redux
            } else {
                Art::Ds
            };
        }
        if mods {
            self.mods = !self.mods;
        }
        if art || mods {
            self.apply(gpu)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_metrics_follow_the_mounted_sheet() -> Result<()> {
        use crate::{hd_font::SHEET, packs::textures};
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("profile");
        let source = dir.path().join("example");
        let image = source.join(SHEET);
        std::fs::create_dir_all(image.parent().unwrap())?;
        std::fs::create_dir_all(&root)?;
        crate::save(&image, &(vec![255; 256].into(), 8, 8))?;
        std::fs::write(
            source.join("pack.json"),
            serde_json::json!({"textures":{"54AF1F0A387E6068":SHEET}}).to_string(),
        )?;
        let mut batch = mido::mods::transaction::Batch::new(&root);
        textures::install_into(&root, &source, &mut batch)?;
        batch.finish()?;
        let game = crate::setup::Game {
            picked: false,
            path: Default::default(),
            ds: None,
            code: Vec::new(),
        };
        let mut options = Options {
            data: Some(root.clone()),
            ..Options::default()
        };
        let mut art = Artwork::open(&options, &game, &root)?;
        assert!(art.hd_labels());
        art.mods = false;
        assert!(!art.hd_labels());
        options.safe_mode = true;
        assert!(!Artwork::open(&options, &game, &root)?.hd_labels());
        Ok(())
    }

    #[test]
    #[ignore = "requires the player's BMTE and AJ9E cartridges"]
    fn software_fallback_is_local_to_interactive_artwork() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let game = crate::setup::Game {
            picked: false,
            path: std::env::var_os("DEMONICA_TEST_REDUX")
                .ok_or("Missing Redux image")?
                .into(),
            ds: Some(Cartridge::open(Path::new(
                &std::env::var_os("DEMONICA_TEST_DS").ok_or("Missing DS image")?,
            ))?),
            code: Vec::new(),
        };
        let mut options = Options {
            data: Some(dir.path().to_owned()),
            art: Art::Ds,
            ..Options::default()
        };
        let mut gpu = Gpu::new();
        let mut live = Artwork::open(&options, &game, dir.path())?;
        assert!(live.selected().is_some());
        live.apply(&mut gpu)?;
        live.switch(&mut gpu, true, true)?;
        assert_eq!(live.current(), Art::Redux);
        assert!(live.selected().is_none());
        assert_eq!(options.art, Art::Ds);

        options.headless = true;
        let mut capture = Artwork::open(&options, &game, dir.path())?;
        assert!(capture.apply(&mut gpu).is_err());
        assert_eq!(capture.current(), Art::Ds);
        Ok(())
    }

    #[test]
    fn narrow_and_wide_portraits_preserve_alpha_edges_and_exclude_padding() {
        for (source, width, center) in [(128usize, 256, 140), (256, 512, 269)] {
            let offset = 28 + source * 256;
            let mut g = vec![0; offset + 512];
            g[offset..offset + 4].copy_from_slice(&[0xff, 0x7f, 0x1f, 0x00]);
            g[28] = 1;
            g[28 + source * 192 - 1] = 1;
            g[28 + source * 192..offset].fill(1);
            let (data, w, h) = portrait(&g, source, width, center);
            assert_eq!((w, h), (width * 4, 1024));
            let left = center as usize * 4 - source * 5 / 2;
            let pixel = |x: usize, y: usize| {
                let pos = (y * w as usize + x) * 4;
                &data[pos..pos + 4]
            };
            assert_eq!(pixel(left, 32), [255, 0, 0, 255]);
            assert_eq!(pixel(left + 4, 36), [255, 0, 0, 255]);
            assert_eq!(pixel(left + 5, 36), [0; 4]);
            assert_eq!(pixel(left + source * 5 - 1, 991), [255, 0, 0, 255]);
            assert_eq!(pixel(left + source * 5 - 1, 992), [0; 4]);
            assert_eq!(data.chunks_exact(4).filter(|p| p[3] != 0).count(), 50);
        }
    }
}
