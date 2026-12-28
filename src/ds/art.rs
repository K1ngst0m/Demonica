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

// A texture pack can come from a command line directory or from the library,
// where the player may have disabled individual categories.
struct Source {
    root: std::path::PathBuf,
    entry: Option<Entry>,
    scale: u32,
}

impl Source {
    fn library(root: &Path, entry: &Entry, scale: u32) -> Self {
        Self {
            root: root.to_owned(),
            entry: Some(entry.clone()),
            scale,
        }
    }

    fn open(&self) -> Result<Pack> {
        match &self.entry {
            Some(entry) => entry.open_with(&self.root, None),
            None => Pack::open(&self.root),
        }
        .ok_or_else(|| "No usable replacement textures".into())
    }
}

const LEGACY_SHEET: &str = "Fonts/Demonica-Noto-v1.png";

// F7 and F8 can be pressed during a save. Prepare both states before
// publishing a change so neither shortcut has to touch the filesystem.
#[derive(Default)]
struct Mounts {
    plain: Option<Arc<Pack>>,
    with_pack: Option<Arc<Pack>>,
    live: Live,
    pack_labels: bool,
}

impl Mounts {
    fn open(
        ds: Option<&Path>,
        user: Option<&Source>,
        font: Option<&Path>,
        warm: bool,
    ) -> Result<Self> {
        let compose = |user: Option<&Source>| -> Result<Option<Arc<Pack>>> {
            let mut pack: Option<Pack> = None;
            // Only the generated font sheets take priority over the player's
            // pack. A custom portrait still overrides its DS counterpart.
            let built_in = |ui| {
                font.and_then(|dir| {
                    Pack::open_filtered(dir, &Default::default(), |file| {
                        file.starts_with("Interface") == ui
                    })
                })
            };
            for layer in [
                built_in(true),
                ds.map(|p| Pack::open(p).ok_or("Cannot read DS artwork"))
                    .transpose()?,
                user.map(Source::open).transpose()?,
                font.map(|_| built_in(false).ok_or("Cannot read HD font"))
                    .transpose()?,
            ]
            .into_iter()
            .flatten()
            {
                if let Some(base) = &mut pack {
                    base.overlay(layer);
                } else {
                    pack = Some(layer);
                }
            }
            if let (Some(src), Some(p)) = (user, pack.as_mut()) {
                if src.entry.as_ref().is_some_and(|e| e.prewarm) {
                    // The inactive F8 mount must not duplicate a full prefetch.
                    // History is armed only on the initially selected art.
                    if warm {
                        mido::mods::prewarm::anticipate(&src.root, p, src.scale, []);
                    }
                }
            }
            Ok(pack.map(Arc::new))
        };
        let mut mounts = Self {
            plain: compose(None)?,
            ..Default::default()
        };
        if let Some(src) = user {
            mounts.with_pack = compose(Some(src))?;
            if let Some(pack) = &mounts.with_pack {
                let entry = src.entry.as_ref();
                mounts.live.bind(&src.root, entry, pack);
                let base = entry.map_or_else(|| src.root.clone(), |e| e.folder(&src.root));
                mounts.pack_labels = pack.counts_in(&base.join(LEGACY_SHEET)).0 != 0;
            }
        }
        Ok(mounts)
    }
}

pub struct Artwork {
    files: Option<TempDir>,
    game_path: std::path::PathBuf,
    font_files: Option<crate::hd_font::cache::Files>,
    source: Option<Source>,
    redux: Mounts,
    ds: Option<Mounts>,
    art: Art,
    allow_software: bool,
    mods: bool,
}

impl Artwork {
    pub fn font_enabled(&self) -> bool {
        self.redux.plain.is_some()
    }
    pub fn native_titles(&self) -> bool {
        self.font_enabled() && !self.mods
    }
    pub fn hd_labels(&self) -> bool {
        // Only legacy Noto packs use the host pen. The built-in masks retain the ROM metrics.
        !self.font_enabled() && self.mods && self.active().pack_labels
    }
    pub fn current(&self) -> Art {
        self.art
    }
    pub fn can_switch(&self) -> bool {
        self.ds.is_some()
    }

    fn active(&self) -> &Mounts {
        match (&self.ds, self.art) {
            (Some(ds), Art::Ds) => ds,
            _ => &self.redux,
        }
    }

    fn prepare_font(&mut self, root: &Path) -> Result<()> {
        if self.font_files.is_none() {
            let game = Title::load(&self.game_path)?;
            self.font_files = Some(crate::hd_font::cache::open(root, &game)?);
        }
        Ok(())
    }

    fn build(&self, user: Option<&Source>, hd: bool) -> Result<(Mounts, Option<Mounts>)> {
        let font = if hd {
            Some(self.font_files.as_ref().ok_or("Missing HD font")?.path())
        } else {
            None
        };
        let redux = Mounts::open(None, user, font, self.art != Art::Ds)?;
        let ds = self
            .files
            .as_ref()
            .map(|d| Mounts::open(Some(d.path()), user, font, self.art == Art::Ds))
            .transpose()?;
        Ok((redux, ds))
    }

    pub fn toggle_font(&mut self, root: &Path, gpu: &mut Gpu) -> Result<()> {
        if !gpu.draws_on_gpu() {
            return Err("HD text needs Vulkan.".into());
        }
        let hd = !self.font_enabled();
        if hd {
            self.prepare_font(root)?;
        }
        let next = self.build(self.source.as_ref(), hd)?;
        crate::settings::set(root, "hd_font", toml_edit::value(hd))?;
        (self.redux, self.ds) = next;
        self.apply(gpu)
    }

    pub fn open(o: &Options, game: &crate::setup::Game, data: &Path) -> Result<Self> {
        let root = o.preferences_dir()?;
        Library::diagnose(&root);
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
        if let Some(cart) = game
            .ds
            .as_ref()
            .filter(|_| !o.console && (!o.headless || o.art == Art::Ds))
        {
            let dir = tempfile::tempdir_in(data)?;
            make(cart, &Title::load(&game.path)?, dir.path())?;
            files = Some(dir);
        }
        let mut art = Self {
            files,
            game_path: game.path.clone(),
            font_files: None,
            source: None,
            redux: Mounts::default(),
            ds: None,
            art: o.art,
            allow_software: packs::managed(o) && !o.replay_pack,
            mods: false,
        };
        if o.hd_font {
            if let Err(e) = art.prepare_font(&root) {
                if !art.allow_software {
                    return Err(e);
                }
                log::warn!("HD text unavailable for this session: {e}");
            }
        }
        let hd = art.font_files.is_some();
        if let Some(path) = &o.textures {
            let source = Source {
                root: path.clone(),
                entry: None,
                scale: 1,
            };
            art.load(Some(source), hd)
                .map_err(|e| format!("{}: {e}", path.display()))?;
        } else if let Some(entry) = entry {
            if let Err(e) = art.load(Some(Source::library(&root, entry, o.resolution)), hd) {
                if o.replay_pack {
                    return Err(e);
                }
                log::warn!("Cannot mount {}: {e}", entry.name);
                art.load(None, hd)?;
            }
        } else {
            if o.replay_pack {
                return Err("No enabled texture pack in replay profile".into());
            }
            art.load(None, hd)?;
        }
        Ok(art)
    }

    fn load(&mut self, source: Option<Source>, hd: bool) -> Result<()> {
        (self.redux, self.ds) = self.build(source.as_ref(), hd)?;
        self.mods = source.is_some();
        self.source = source;
        Ok(())
    }

    pub fn pack_status(&self) -> &'static str {
        if self.mods {
            "Active"
        } else if self.source.is_some() {
            "Paused"
        } else {
            "Off"
        }
    }

    pub fn counts(&self, entry: &Entry) -> Option<(usize, usize)> {
        if !self.mods {
            return None;
        }
        self.active().live.counts(entry)
    }

    pub fn summary(&self) -> usize {
        let selected = self.selected();
        mido::support::diagnostics::facts(&[("texture_pack", selected.is_some() as u64)]);
        mido::metrics::texture_summary(selected.as_deref());
        if let (Some(pack), Some(src)) = (selected, &self.source) {
            let dir = src
                .entry
                .as_ref()
                .map_or_else(|| src.root.clone(), |e| e.folder(&src.root));
            let (keys, decoded) = pack.counts_in(&dir);
            mido::support::diagnostics::facts(&[
                ("user_texture_keys", keys as u64),
                ("user_decoded", decoded as u64),
            ]);
            let prewarm = src.entry.as_ref().is_some_and(|e| e.prewarm);
            let categories = src.entry.as_ref().map(|e| {
                e.counts
                    .keys()
                    .filter(|k| !e.disabled.contains(k))
                    .collect::<Vec<_>>()
            });
            println!("user_texture_keys={keys} user_decoded={decoded} prewarm={prewarm} categories={categories:?}");
            return decoded;
        }
        0
    }
    pub fn reload(&mut self, root: &Path, entry: Option<&Entry>, gpu: &mut Gpu) -> Result<()> {
        let source = entry
            .filter(|e| e.selected() != 0)
            .map(|e| Source::library(root, e, gpu.scale()));
        if source.is_some() && !gpu.draws_on_gpu() {
            return Err("Texture packs need Vulkan".into());
        }
        self.load(source, self.font_enabled())?;
        self.apply(gpu)
    }

    fn selected(&self) -> Option<Arc<Pack>> {
        let mounts = self.active();
        if self.mods {
            mounts.with_pack.clone()
        } else {
            mounts.plain.clone()
        }
    }

    pub fn apply(&mut self, gpu: &mut Gpu) -> Result<()> {
        // Startup recovery can land on a software renderer after the
        // artwork preference has been loaded. Let players reach settings
        // without rewriting that preference or changing their campaign.
        if self.allow_software && self.selected().is_some() && !gpu.draws_on_gpu() {
            self.redux.plain = None;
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
        println!("hd_font={}", self.font_enabled());
        Ok(())
    }

    pub fn switch(&mut self, gpu: &mut Gpu, art: bool, mods: bool) -> Result<()> {
        if !gpu.draws_on_gpu() {
            return Ok(());
        }
        let art = art && self.can_switch();
        let mods = mods && self.source.is_some();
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
    fn generated_font_only_overrides_its_own_keys() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let make = |name: &str, keys: &[&str]| -> Result<_> {
            let folder = dir.path().join(name);
            fs::create_dir_all(&folder)?;
            crate::save(&folder.join("sample.png"), &(vec![255; 256].into(), 8, 8))?;
            let keys: BTreeMap<_, _> = keys.iter().map(|k| (*k, "sample.png")).collect();
            fs::write(
                folder.join("pack.json"),
                serde_json::to_vec(&serde_json::json!({"textures":keys}))?,
            )?;
            Ok(folder)
        };
        let ds = make("ds", &["0101010101010101", "0202020202020202"])?;
        let user = Source {
            root: make("pack", &["0202020202020202", "0303030303030303"])?,
            entry: None,
            scale: 1,
        };
        let hd = make("font", &["0303030303030303"])?;
        let mounts = Mounts::open(Some(&ds), Some(&user), Some(&hd), false)?;
        let winners = |p: &Pack| [&ds, &user.root, &hd].map(|path| p.counts_in(path).0);
        assert_eq!(winners(mounts.with_pack.as_ref().unwrap()), [1, 1, 1]);
        assert_eq!(winners(mounts.plain.as_ref().unwrap()), [2, 0, 1]);
        // An HD interface sheet is a fallback. A player who has
        // replaced that sheet should still see their own version.
        let panel = hd.join("Interface");
        fs::create_dir(&panel)?;
        fs::copy(hd.join("sample.png"), panel.join("field.png"))?;
        fs::write(
            hd.join("pack.json"),
            serde_json::json!({"textures":{
                "0303030303030303":"sample.png","0202020202020202":"Interface/field.png",
                "0404040404040404":"Interface/field.png"
            }})
            .to_string(),
        )?;
        let ui = Mounts::open(Some(&ds), Some(&user), Some(&hd), false)?;
        assert_eq!(winners(ui.with_pack.as_ref().unwrap()), [1, 1, 2]);
        assert_eq!(winners(ui.plain.as_ref().unwrap()), [2, 0, 2]);
        let off = Mounts::open(Some(&ds), Some(&user), None, false)?;
        assert_eq!(winners(off.with_pack.as_ref().unwrap()), [1, 2, 0]);
        Ok(())
    }

    #[test]
    fn label_metrics_follow_the_mounted_sheet() -> Result<()> {
        use crate::packs::textures;
        const SHEET: &str = LEGACY_SHEET;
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
            hd_font: true,
            ..Options::default()
        };
        let mut gpu = Gpu::new();
        let mut live = Artwork::open(&options, &game, dir.path())?;
        assert!(live.font_enabled() && !live.hd_labels());
        assert!(live.selected().is_some());
        live.apply(&mut gpu)?;
        live.switch(&mut gpu, true, true)?;
        assert_eq!(live.current(), Art::Redux);
        assert!(live.selected().is_none());
        assert!(!live.hd_labels());
        assert!(options.hd_font);
        assert!(live.toggle_font(dir.path(), &mut gpu).is_err());
        assert!(!dir.path().join("settings.toml").exists());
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
