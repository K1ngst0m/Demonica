//! API 1 packages share Mido's installer, transaction, selection and controller
//! UI. SJ uses banked messages and can already have a Classic RomFS donor.
//! Build one immutable image and check the actual mounted tree before commit.
use crate::{
    ds,
    redux::{CODE as CODE_SHA, USA as TITLE},
    Result,
};
use mido::mods::{
    charset, claim, language, local, original, safe_path, transaction::Batch, Conflict, Manifest,
    Profile,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
use zakuro_fs::{
    layered::{Donor, Layered},
    RomImage, Title,
};

#[rustfmt::skip]
#[allow(dead_code, reason="SJ has no bundled language resources")]
#[path="../engine/adapters/install.rs"]
mod install;
#[rustfmt::skip]
#[allow(dead_code, reason="SJ uses a single installed profile")]
#[path="../engine/adapters/selection.rs"]
mod selection;
mod mbm;
pub use selection::{PackageAction, Selection};

const TITLE_NAME: &str = "Demonica USA";
const ARCHIVE: bool = false;
const EXTRA_EXTENSIONS: &[&str] = &[];
const TRANSLATIONS: &[install::Translation] = &[];
// The IV script hooks, bundled examples and known IV add-ons do not apply
// to this title. Reject those capabilities before changing the catalog.
type Extra = ();
fn normalize_archive(_: &mut fs::File, _: &dyn Fn(u8) -> bool) -> Result<Option<fs::File>> {
    Ok(None)
}
fn inspect_extra(_: &Path, _: &Path, _: fs::File, _: &dyn Fn(u8) -> bool) -> Result<Option<Extra>> {
    Ok(None)
}
fn example_manifest(_: &str) -> Result<&'static str> {
    Err("No bundled SJ packages".into())
}
mod bundled {
    pub fn bundled(_: &str) -> super::Result<std::fs::File> {
        Err("No bundled SJ packages".into())
    }
}
mod logic {
    pub struct Rule;
    impl Rule {
        pub fn new(_: &str) -> super::Result<Self> {
            Err("IV script hooks cannot run in Strange Journey".into())
        }
    }
}

#[derive(Clone)]
pub struct Options {
    data: PathBuf,
    profile: Option<PathBuf>,
    safe_mode: bool,
    game: PathBuf,
    campaign: PathBuf,
    classic: Option<Arc<Donor>>,
    pub text_locale: String,
}
pub struct Active {
    pub options: Options,
    pub selection: Selection,
    pub donor: Option<Arc<Donor>>,
    pub locale: Option<String>,
    pub languages: Vec<String>,
}

impl Options {
    pub fn new(
        o: &crate::Options,
        game: &Path,
        campaign: &Path,
        classic: Option<Arc<Donor>>,
    ) -> Result<Self> {
        let data = o.preferences_dir()?;
        let text_locale = crate::settings::text_locale(&crate::settings::read(&data)?).to_owned();
        Ok(Self {
            data,
            text_locale,
            profile: None,
            safe_mode: o.safe_mode,
            game: game.into(),
            campaign: campaign.into(),
            classic,
        })
    }
    pub fn install(&self, archive: &Path, batch: &mut Batch) -> Result<()> {
        install::install_into(&self.data, Some(self), Some(archive), &[], batch)
    }
}

impl Active {
    pub fn load(o: Options, recover: bool) -> Result<Self> {
        let loaded = install::Catalog::read(&o.data)
            .and_then(|catalog| Self::build(&o, &catalog, None, &BTreeSet::new()));
        match loaded {
            Ok(active) => {
                for (id, v) in active.selection.loaded_versions() {
                    println!("package={id} version={v}");
                }
                if let Some(locale) = &active.locale {
                    println!("package_language={locale}")
                }
                Ok(active)
            }
            Err(e) if recover => {
                log::error!("Mod packages skipped: {e}");
                let selection =
                    Selection::recover(&o.data, &o.data.join("profile.toml"), e.to_string());
                Ok(Self {
                    donor: o.classic.clone(),
                    options: o,
                    selection,
                    locale: None,
                    languages: vec![],
                })
            }
            Err(e) => Err(e),
        }
    }
    fn verify_plan(
        o: &Options,
        catalog: &install::Catalog,
        selection: Option<&Selection>,
    ) -> Result<()> {
        let current = install::Catalog::read(&o.data)?;
        let changed = catalog
            .packages
            .iter()
            .filter(|p| !current.packages.contains(p))
            .map(|p| p.id.as_str())
            .collect();
        Self::build(o, catalog, selection, &changed)
            .map(drop)
            .map_err(|e| {
                if let (Some(_), Some(c)) = (selection, e.downcast_ref::<Conflict>()) {
                    c.notice().into()
                } else {
                    e
                }
            })
    }

    fn build(
        o: &Options,
        catalog: &install::Catalog,
        proposed: Option<&Selection>,
        changed: &BTreeSet<&str>,
    ) -> Result<Self> {
        let source = o.data.join("profile.toml");
        let mut plan: Profile = match fs::read_to_string(&source) {
            Ok(s) => toml::from_str(&s)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Profile {
                packages: vec![],
                textures: None,
            },
            Err(e) => return Err(e.into()),
        };
        if plan.textures.is_some() {
            return Err("Use Texture packs for texture settings".into());
        }
        let mut selection = Selection::read(&o.data, &source, &plan.packages, catalog)?;
        plan.packages
            .extend(catalog.packages.iter().map(|p| p.id.clone()));
        let mut unique = BTreeSet::new();
        for id in &plan.packages {
            install::identifier(id)?;
            if !unique.insert(id.clone()) {
                return Err(format!("Repeated package {id}").into());
            }
        }
        proposed.unwrap_or(&selection).filter(&mut plan);
        let mut active = BTreeSet::new();
        let mut locale = None;
        let mut languages = Vec::new();
        let mut donor = o.classic.clone();
        if !plan.packages.is_empty() || !changed.is_empty() {
            let mut t = Title::load(&o.game)?;
            let mut files = Files::default();
            let mut excluded = BTreeMap::new();
            // Check a new or updated package even when it will stay off.
            // Never read disabled, unchanged files on a recovery launch.
            let inactive = changed
                .iter()
                .filter(|id| !plan.packages.iter().any(|p| p == **id));
            let queue = plan
                .packages
                .iter()
                .map(|id| (id.as_str(), true))
                .chain(inactive.map(|id| (*id, false)));
            for (id, enabled) in queue {
                let (parent, dir) = match catalog.directory(&o.data, id) {
                    Some(path) => (o.data.join("mods/packages"), path),
                    None => (o.data.clone(), o.data.join(id)),
                };
                if !dir.symlink_metadata().is_ok_and(|m| m.is_dir())
                    || !dir.canonicalize()?.starts_with(parent.canonicalize()?)
                {
                    return Err(format!("Cannot open package {id}").into());
                }
                let dir = dir.canonicalize()?;
                let data = local(&dir, "mod.toml")?;
                let m: Manifest = toml::from_str(std::str::from_utf8(&data)?)?;
                install::check_manifest(&m)?;
                if m.id != id
                    || catalog
                        .packages
                        .iter()
                        .any(|p| p.id == id && p.version != m.version)
                {
                    return Err(format!("Check the installed manifest for {id}").into());
                }
                selection.version(id, &m.version);
                // Match Mido's language filter before dependency and file claims.
                // Auto keeps existing single-translation profiles working and
                // follows load order if the player installs another language.
                let mut mount = enabled;
                if let Some(spec) = &m.language {
                    let code = &spec.locale;
                    if matches!(code.as_str(), "" | "auto" | "original")
                        || code.len() > 32
                        || !code
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    {
                        return Err(format!("Invalid language in {id}").into());
                    }
                    if enabled {
                        if !languages.contains(code) {
                            languages.push(code.clone());
                        }
                        mount = if o.text_locale == "auto" {
                            code == &languages[0]
                        } else {
                            code == &o.text_locale
                        };
                        if mount {
                            locale = Some(code.clone());
                        }
                    }
                }
                if !mount {
                    if changed.contains(id) {
                        Files::default().add(&t, &dir, &m)?;
                    }
                    continue;
                }
                for dep in &m.requires {
                    if !active.contains(dep) {
                        return Err(Conflict::dependency(
                            id,
                            dep,
                            &plan.packages,
                            selection.contains(dep),
                        )
                        .into());
                    }
                }
                if let Some(prev) = excluded.get(id) {
                    return Err(Conflict::Excludes(String::clone(prev), id.to_owned()).into());
                }
                for other in &m.conflicts {
                    if active.contains(other) {
                        return Err(Conflict::Excludes(other.clone(), id.to_owned()).into());
                    }
                    excluded.insert(other.clone(), id.to_owned());
                }
                files.add(&t, &dir, &m)?;
                active.insert(id.to_owned());
            }
            // A profile containing only translations can legitimately mount
            // nothing. Keep the original cartridge or Classic layer in that case.
            if !active.is_empty() {
                let overlay = files.mount(o)?;
                // Stage against the actual campaign, including loose LayeredFS
                // files. Let the same engine code reject ambiguous replacements.
                let root = zakuro_core::mods::dir(&o.campaign, TITLE);
                t.layered = Layered::with_donor(
                    t.romfs.as_ref().ok_or("Missing RomFS")?,
                    t.image().data(),
                    &root,
                    Some(&overlay),
                )?
                .map(Arc::new);
                if let Some(ds) = &o.classic {
                    ds::rules::verify_layer(&t, ds)?
                }
                donor = Some(Arc::new(overlay));
            }
        }
        // Disabling the current translation can fall back to English. Reject a
        // new explicit selection if this same edit also removes its last pack.
        if proposed.is_some()
            && locale.is_none()
            && !matches!(o.text_locale.as_str(), "auto" | "original")
            && crate::settings::text_locale(&crate::settings::read(&o.data)?) != o.text_locale
        {
            return Err(mido::i18n::PACKAGE_REQUIRED.into());
        }
        selection.set_loaded(&active);
        Ok(Self {
            options: o.clone(),
            selection,
            donor,
            locale,
            languages,
        })
    }
}

#[derive(Default)]
struct Files {
    owners: BTreeMap<String, String>,
    data: BTreeMap<String, Vec<u8>>,
    total: usize,
}
impl Files {
    fn insert(&mut self, target: &str, bytes: Vec<u8>) -> Result<()> {
        let previous = self.data.get(target);
        let total = self.total - previous.map_or(0, Vec::len) + bytes.len();
        if bytes.is_empty()
            || bytes.len() > 32 << 20
            || total > 512 << 20
            || (previous.is_none() && self.data.len() >= 32768)
        {
            return Err(format!("Invalid mod file size or too many files at {target}").into());
        }
        self.total = total;
        self.data.insert(target.into(), bytes);
        Ok(())
    }
    fn add(&mut self, t: &Title, dir: &Path, m: &Manifest) -> Result<()> {
        if m.font.is_some()
            || m.code_patch.is_some()
            || m.battle_reward.is_some()
            || m.battle_experience.is_some()
            || m.skill_cost.is_some()
            || !m.archive.is_empty()
            || !m.models.is_empty()
            || !m.ui.is_empty()
        {
            return Err(format!("{} requires features not supported by Demonica", m.id).into());
        }
        let translated = m
            .language
            .as_ref()
            .map(|spec| language::collect(dir, spec))
            .transpose()?
            .unwrap_or_default();
        if m.files.is_empty() && translated.is_empty() && m.messages.is_empty() {
            return Err(format!("{} has no RomFS changes", m.id).into());
        }
        for (target, path) in m.files.iter().chain(&translated) {
            let base = original(t, target)?;
            let key = target.to_ascii_lowercase();
            if self.owners.contains_key(&format!("text/{key}")) {
                return Err(format!("Whole file overlaps a message edit at {target}").into());
            }
            claim(&mut self.owners, format!("romfs/{key}"), m)?;
            let bytes = local(dir, path)?;
            if key.ends_with(".mbm") && base.starts_with(b"TBB1") {
                mbm::validate(base, &bytes).map_err(|e| format!("{} / {target} ({e})", m.id))?
            } else if translated.contains_key(target) {
                language::validate(target, base, &bytes)?
            }
            self.insert(target, bytes)?;
        }
        for edit in &m.messages {
            let (target, bank) = match edit.file.rsplit_once('#') {
                Some((name, index)) => (name, index.parse::<usize>()?),
                None => (edit.file.as_str(), 0),
            };
            let key = target.to_ascii_lowercase();
            if self.owners.contains_key(&format!("romfs/{key}")) {
                return Err(format!("Message edit overlaps a whole file at {target}").into());
            }
            self.owners.insert(format!("text/{key}"), m.id.clone());
            claim(&mut self.owners, format!("msg/{key}#{bank}/{}", edit.id), m)?;
            let old = self
                .data
                .get(target)
                .map(Vec::as_slice)
                .unwrap_or(original(t, target)?);
            let new = mbm::patch(old, bank, edit)
                .map_err(|e| format!("{} at {} id {}: {e}", m.id, edit.file, edit.id))?;
            self.insert(target, new)?;
        }
        Ok(())
    }
    fn mount(self, o: &Options) -> Result<Donor> {
        let mut out = tempfile::NamedTempFile::new_in(&o.data)?;
        let mut files = BTreeMap::new();
        let mut offset = 0;
        if let Some(ds) = &o.classic {
            files = ds.files.clone();
            out.write_all(ds.image.data())?;
            offset = ds.image.len() as u64;
        }
        for (path, data) in self.data {
            if files
                .insert(path.clone(), (offset, data.len() as u64))
                .is_some()
            {
                return Err(format!("Mod conflicts with Classic preview at {path}").into());
            }
            out.write_all(&data)?;
            offset += data.len() as u64;
        }
        Ok(Donor {
            image: Arc::new(RomImage::open(out.path())?),
            files,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_counts_only_the_final_file() -> Result<()> {
        let mut files = Files::default();
        files.insert("bank", vec![1; 80])?;
        files.insert("another", vec![2; 10])?;
        files.insert("bank", vec![3; 60])?;
        assert_eq!(files.total, 70);
        assert_eq!(files.data.len(), 2);
        Ok(())
    }

    #[test]
    #[ignore = "requires the US Redux image"]
    fn example_patches_both_prompts_without_replacing_other_banks() -> Result<()> {
        let package: Manifest = toml::from_str(include_str!("../examples/load-prompt/mod.toml"))?;
        install::check_manifest(&package)?;
        let path = std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux")?;
        let game = Title::load(Path::new(&path))?;
        let mut files = Files::default();
        files.add(&game, Path::new("."), &package)?;
        let file = "SaveLoad/SaveLoadMess.mbm";
        mbm::validate(original(&game, file)?, &files.data[file])?;
        assert!(files.add(&game, Path::new("."), &package).is_err());
        Ok(())
    }
}
