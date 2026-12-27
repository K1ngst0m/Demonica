//! Launcher and standalone preferences. Recordings always use explicit flags.
use crate::{campaign::Campaign, options::Options};
use mido::Result;
use std::{ffi::OsString, fs, path::Path};
use toml_edit::DocumentMut;

pub fn read(root: &Path) -> Result<DocumentMut> {
    mido::profile::read_settings(root)
}

pub fn apply(o: &mut Options, args: &[OsString]) -> Result<()> {
    // Recovery only needs the profile, even if artwork or display settings
    // cannot be loaded. It never requires either cartridge.
    if o.saves.is_some() {
        if !o.campaign_locked() {
            o.campaign = campaign(&read(&o.preferences_dir()?)?)?;
        }
        return Ok(());
    }
    if !o.prepare && (o.verify || o.headless || o.replay.is_some() || o.console) {
        return Ok(());
    }
    let prefs = read(&o.preferences_dir()?)?;
    configure(o, args, &prefs)?;
    if o.ds.is_none() && crate::options::launcher().is_none() && (!o.prepare || o.needs_ds()) {
        o.ds = fs::read_to_string(o.preferences_dir()?.join("ds.path"))
            .ok()
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_file());
    }
    Ok(())
}

fn explicit(args: &[OsString], key: &str) -> bool {
    args.iter().any(|arg| {
        arg.to_str()
            .is_some_and(|a| a.split('=').next() == Some(key))
    })
}
fn campaign(prefs: &DocumentMut) -> Result<Campaign> {
    match prefs.get("campaign") {
        Some(c) => Ok(c
            .as_str()
            .ok_or("Invalid campaign in settings.toml")?
            .parse()?),
        None => Ok(Campaign::Redux),
    }
}

fn configure(o: &mut Options, args: &[OsString], prefs: &DocumentMut) -> Result<()> {
    let explicit = |key| explicit(args, key);
    let number = |name: &str, default: u32, min: u32, max: u32| -> Result<u32> {
        let Some(v) = prefs.get(name) else {
            return Ok(default);
        };
        v.as_integer()
            .and_then(|x| u32::try_from(x).ok())
            .filter(|n| (min..=max).contains(n))
            .ok_or_else(|| format!("Use {name} = {min}..{max} in settings.toml").into())
    };
    let name = |key: &str| -> Result<&str> {
        prefs.get(key).map_or(Ok("redux"), |v| {
            v.as_str()
                .ok_or_else(|| format!("Invalid {key} in settings.toml").into())
        })
    };
    if !o.campaign_locked() {
        o.campaign = campaign(prefs)?;
    }
    if !explicit("--art") {
        o.art = name("art")?.parse()?;
    }
    // The Launcher can change either choice before Setup, with or without
    // a mod ZIP. Check the same inputs as Play, without opening a display.
    if o.prepare {
        return Ok(());
    }
    if !explicit("--minimap") && prefs.contains_key("minimap") {
        o.minimap = name("minimap")?.parse()?;
    }
    if let Some(v) = prefs.get("fit_dungeon") {
        o.fit_dungeon = v
            .as_bool()
            .ok_or("Use fit_dungeon = true or false in settings.toml")?;
    }
    o.speed = crate::desktop::speed::Config::read(prefs);
    if !o.safe_mode {
        o.effects = crate::display::Effects::read(prefs);
        o.anisotropy = prefs
            .get("anisotropy")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
    }
    if !explicit("--exp") {
        o.boost.exp = number("exp", 1, 1, 8)?;
    }
    if !explicit("--macca") {
        o.boost.macca = number("macca", 1, 1, 8)?;
    }
    if !o.safe_mode && !explicit("--hd-font") {
        o.hd_font = prefs
            .get("hd_font")
            .map(|v| {
                v.as_bool()
                    .ok_or("Use hd_font = true or false in settings.toml")
            })
            .transpose()?
            .unwrap_or(false);
    }
    if !explicit("--interpolation") && !explicit("--no-interpolation") {
        o.interpolation = prefs
            .get("interpolation")
            .map(|v| {
                v.as_bool()
                    .ok_or("Use interpolation = true or false in settings.toml")
            })
            .transpose()?
            .unwrap_or(!o.safe_mode);
    }
    if !explicit("--resolution") {
        o.resolution = number("resolution", 2, 1, 4)?;
    }
    o.menu_language = prefs
        .get("menu_language")
        .and_then(|v| v.as_str())
        .unwrap_or("en")
        .to_owned();
    if !explicit("--mute") && !explicit("--unmute") {
        o.mute = prefs
            .get("mute")
            .map(|v| {
                v.as_bool()
                    .ok_or("Use mute = true or false in settings.toml")
            })
            .transpose()?
            .unwrap_or(false);
    }
    if !explicit("--volume") {
        o.volume = number("volume", 100, 0, 100)? as u8;
    }
    if !o.windowed && !o.fullscreen {
        match prefs
            .get("window")
            .and_then(|v| v.as_str())
            .unwrap_or("auto")
        {
            "auto" => (),
            "windowed" => o.windowed = true,
            "fullscreen" => o.fullscreen = true,
            _ => return Err("Unknown window mode in settings.toml".into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ds::art::Art;

    #[test]
    fn window_shape_is_independent_of_the_dungeon_setting() -> Result<()> {
        let mut o = Options::parse(["--aspect".into(), "16:9".into()])?.unwrap();
        assert!(o.fit_dungeon);
        configure(&mut o, &[], &"fit_dungeon = false".parse()?)?;
        assert!(!o.fit_dungeon);
        assert_eq!(o.size, (1280, 720));
        assert!(configure(&mut o, &[], &"fit_dungeon = 1".parse()?).is_err());
        assert!(Options::parse(["--aspect".into(), "0:0".into()]).is_err());
        Ok(())
    }

    #[test]
    fn text_selection_rolls_back_and_respects_launcher_edits() -> Result<()> {
        use mido::mods::transaction::Batch;
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let file = root.join("settings.toml");
        let initial = "# keep\ncustom = 42\n";
        fs::write(&file, initial)?;
        {
            let mut batch = Batch::new(root);
            stage_text_locale(root, "auto", "es", &mut batch)?;
        }
        assert_eq!(fs::read_to_string(&file)?, initial);
        let mut batch = Batch::new(root);
        stage_text_locale(root, "auto", "fr", &mut batch)?;
        batch.finish()?;
        assert!(fs::read_to_string(&file)?.starts_with(initial));
        assert!(stage_text_locale(root, "auto", "es", &mut Batch::new(root)).is_err());
        assert_eq!(text_locale(&read(root)?), "fr");
        Ok(())
    }

    #[test]
    fn motion_is_optional_and_keeps_console_timing() -> Result<()> {
        let prefs = "interpolation = true".parse()?;
        let mut o = Options::default();
        configure(&mut o, &[], &DocumentMut::new())?;
        assert!(o.interpolation);
        configure(&mut o, &[], &"interpolation = false".parse()?)?;
        assert!(!o.interpolation);
        configure(&mut o, &[], &prefs)?;
        assert!(o.interpolation);
        assert!(configure(&mut o, &[], &"interpolation=1".parse()?).is_err());
        for (flag, saved, enabled) in [
            ("--interpolation", false, true),
            ("--no-interpolation", true, false),
        ] {
            let args = [OsString::from(flag)];
            let mut o = Options::parse(args.clone())?.unwrap();
            configure(&mut o, &args, &format!("interpolation = {saved}").parse()?)?;
            assert_eq!(o.interpolation, enabled);
        }
        let console = Options::parse(["--console".into(), "--interpolation".into()])?.unwrap();
        assert!(!console.interpolation);
        Ok(())
    }

    #[test]
    fn minimap_setting_is_overridable_for_replays() -> Result<()> {
        use crate::field::Minimap;
        let mut o = Options::default();
        assert_eq!(o.minimap, Minimap::Nearby);
        for m in Minimap::CHOICES {
            let doc = format!("minimap = '{}'", m.key()).parse()?;
            configure(&mut o, &[], &doc)?;
            assert_eq!(o.minimap, m);
        }
        let flags = [OsString::from("--minimap=overview")];
        let mut replay = Options::parse(flags.clone())?.unwrap();
        configure(&mut replay, &flags, &"minimap='off'".parse()?)?;
        assert_eq!(replay.minimap, Minimap::Overview);
        assert!(Options::parse(["--minimap=auto".into()]).is_err());
        Ok(())
    }

    #[test]
    fn game_fonts_are_optional_and_skipped_in_safe_mode() -> Result<()> {
        let mut o = Options::default();
        configure(&mut o, &[], &DocumentMut::new())?;
        assert!(!o.hd_font);
        configure(&mut o, &[], &"hd_font = true".parse()?)?;
        assert!(o.hd_font);
        configure(&mut o, &["--hd-font".into()], &"hd_font = false".parse()?)?;
        assert!(o.hd_font);
        assert!(configure(&mut o, &[], &"hd_font = 2".parse()?).is_err());
        let mut safe = Options {
            safe_mode: true,
            ..Default::default()
        };
        configure(&mut safe, &[], &"hd_font = true".parse()?)?;
        assert!(!safe.hd_font);
        Ok(())
    }

    #[test]
    fn setup_and_play_resolve_the_same_cartridges() -> Result<()> {
        for (saved, rules, art, required) in [
            ("", Campaign::Redux, Art::Redux, false),
            (
                "campaign='classic-preview'",
                Campaign::ClassicPreview,
                Art::Redux,
                true,
            ),
            ("art='ds'", Campaign::Redux, Art::Ds, true),
            (
                "campaign='classic-preview'\nart='ds'",
                Campaign::ClassicPreview,
                Art::Ds,
                true,
            ),
        ] {
            let prefs = saved.parse::<DocumentMut>()?;
            for flags in [
                "",
                "--prepare",
                "--prepare --textures t.zip",
                "--prepare --mod m.zip",
            ] {
                let args: Vec<_> = flags.split_whitespace().map(OsString::from).collect();
                let mut o = Options::parse(args.clone())?.unwrap();
                configure(&mut o, &args, &prefs)?;
                assert_eq!((o.campaign, o.art, o.needs_ds()), (rules, art, required));
            }
        }
        let prefs = "campaign='classic-preview'\nart='ds'\nvolume=150".parse::<DocumentMut>()?;
        for flags in ["--campaign=redux --art=redux", "--data private --art redux"] {
            let args: Vec<_> = format!("--prepare {flags}")
                .split_whitespace()
                .map(OsString::from)
                .collect();
            let mut o = Options::parse(args.clone())?.unwrap();
            configure(&mut o, &args, &prefs)?;
            assert_eq!(o.campaign, Campaign::Redux);
            assert!(!o.needs_ds());
        }
        Ok(())
    }

    #[test]
    fn switches_do_not_override_explicit_or_isolated_profiles() -> Result<()> {
        let file:DocumentMut="campaign='classic-preview'\nart='ds'\nexp=8\nmacca=7\nresolution=3\nvolume=45\nmute=true\nwindow='fullscreen'".parse()?;
        let args: Vec<_> = [
            "--data",
            "fixture",
            "--ds",
            "ds.nds",
            "--macca=1",
            "--art",
            "redux",
            "--windowed",
            "--volume",
            "0",
        ]
        .map(OsString::from)
        .into();
        let mut o = Options::parse(args.clone())?.unwrap();
        configure(&mut o, &args, &file)?;
        assert_eq!(o.campaign, Campaign::Redux);
        assert_eq!(o.art, Art::Redux);
        assert_eq!(
            (o.boost.exp, o.boost.macca, o.volume, o.resolution),
            (8, 1, 0, 3)
        );
        assert!(o.windowed && !o.fullscreen);
        assert!(o.campaign_locked());
        for flags in [vec!["--campaign=redux"], vec!["--campaign", "redux"]] {
            let args: Vec<_> = flags.into_iter().map(OsString::from).collect();
            let mut fixed = Options::parse(args.clone())?.unwrap();
            configure(&mut fixed, &args, &file)?;
            assert!(fixed.campaign_locked());
            assert_eq!(fixed.campaign, Campaign::Redux);
        }
        let mut o = Options::parse([])?.unwrap();
        assert!(!o.campaign_locked());
        configure(&mut o, &[], &file)?;
        assert_eq!((o.campaign, o.art), (Campaign::ClassicPreview, Art::Ds));
        assert!(o.mute);
        assert_eq!((o.boost.exp, o.boost.macca, o.volume), (8, 7, 45));
        assert!(o.fullscreen);
        for bad in [
            "resolution=5",
            "exp=0",
            "mute=1",
            "volume=101",
            "art='other'",
            "campaign='broken'",
        ] {
            assert!(configure(&mut o, &[], &bad.parse()?).is_err(), "{bad}");
        }
        Ok(())
    }
    #[test]
    fn launcher_keeps_both_save_trees_and_replay_ignores_preferences() -> Result<()> {
        let d = tempfile::tempdir()?;
        let root = d.path().to_path_buf();
        let redux = Campaign::Redux.launcher_dir(root.clone())?;
        assert_eq!(redux, root);
        let classic = Campaign::ClassicPreview.launcher_dir(root.clone())?;
        let _r = Campaign::Redux.session(&redux)?;
        fs::create_dir_all(redux.join("user"))?;
        fs::write(redux.join("user/test"), b"legacy")?;
        let original = mido::saves::hash(&redux.join("user"), None)?;
        let _c = Campaign::ClassicPreview.session(&classic)?;
        assert!(classic.join("user/.demonica-campaign").is_file());
        assert_eq!(original, mido::saves::hash(&redux.join("user"), None)?);
        fs::write(
            root.join("settings.toml"),
            "exp=8\nart='ds'\nmenu_language='ja'",
        )?;
        let mut o = Options::parse([
            "--raw-replay".into(),
            "inputs".into(),
            "--data".into(),
            root.into_os_string(),
        ])?
        .unwrap();
        apply(&mut o, &[])?;
        assert_eq!(o.art, Art::Redux);
        assert_eq!(o.boost.exp, 1);
        assert!(o.menu_language.is_empty());
        Ok(())
    }
}

pub fn text_locale(prefs: &DocumentMut) -> &str {
    prefs
        .get("text_locale")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
}

/// Commit the language and the enabled mod list as one Mido transaction.
pub fn stage_text_locale(
    root: &Path,
    old: &str,
    new: &str,
    batch: &mut mido::mods::transaction::Batch,
) -> Result<()> {
    let mut prefs = read(root)?;
    if text_locale(&prefs) != old {
        return Err("Game text changed on disk. Reopen the game first.".into());
    }
    replace(&mut prefs, "text_locale", toml_edit::value(new));
    let tmp = mido::mods::transaction::stage_text(root, &prefs.to_string())?;
    batch.publish(&root.join("settings.toml"), tmp)
}

/// Change just the chosen field. Keep launcher edits, comments and unrelated
/// settings, including when the current run has explicit command-line options.
pub fn set(root: &Path, key: &str, value: toml_edit::Item) -> Result<()> {
    let mut prefs = read(root)?;
    replace(&mut prefs, key, value);
    crate::setup::atomic(root, "settings.toml", &prefs.to_string())
}

// The two settings depend on the same missing file. Commit both or neither.
pub fn return_to_redux(root: &Path) -> Result<()> {
    let mut prefs = read(root)?;
    for key in ["art", "campaign"] {
        if prefs.contains_key(key) {
            replace(&mut prefs, key, toml_edit::value("redux"));
        }
    }
    crate::setup::atomic(root, "settings.toml", &prefs.to_string())
}

fn replace(prefs: &mut DocumentMut, key: &str, mut value: toml_edit::Item) {
    if let Some(old) = prefs.get(key).and_then(|v| v.as_value()) {
        if let Some(new) = value.as_value_mut() {
            *new.decor_mut() = old.decor().clone();
        }
    }
    prefs[key] = value;
}

#[test]
fn ds_recovery_changes_only_the_dependent_preferences() -> Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("settings.toml");
    fs::write(
        &p,
        "campaign = 'classic-preview' # save tree\nart = 'ds'\nexp = 4\n[other]\ncustom = 3\n",
    )?;
    return_to_redux(d.path())?;
    let settings = read(d.path())?;
    assert_eq!(campaign(&settings)?, Campaign::Redux);
    assert_eq!(settings["art"].as_str(), Some("redux"));
    assert_eq!(settings["other"]["custom"].as_integer(), Some(3));
    assert!(fs::read_to_string(&p)?.contains("# save tree"));
    fs::write(&p, "art = 'ds'\n")?;
    return_to_redux(d.path())?;
    assert!(!read(d.path())?.contains_key("campaign"));
    Ok(())
}

#[test]
fn editing_a_single_setting_preserves_other_values() -> Result<()> {
    let d = tempfile::tempdir()?;
    fs::write(
        d.path().join("settings.toml"),
        "exp = 4 # keep\nmacca = 3\n[custom]\nx = 9\n",
    )?;
    set(d.path(), "exp", toml_edit::value(7))?;
    let prefs = read(d.path())?;
    assert_eq!(prefs["exp"].as_integer(), Some(7));
    assert!(prefs.to_string().contains("# keep"));
    assert_eq!(prefs["custom"]["x"].as_integer(), Some(9));
    assert_eq!(prefs["macca"].as_integer(), Some(3));
    Ok(())
}

#[test]
fn offline_recovery_uses_only_campaign_and_keeps_explicit_choices() -> Result<()> {
    assert_eq!(
        campaign(&"campaign='classic-preview'\nvolume=130".parse()?)?,
        Campaign::ClassicPreview
    );
    assert!(campaign(&"campaign=42".parse()?).is_err());
    for args in [
        vec!["--campaign=redux", "--list-backups"],
        vec!["--backup", "--data", "explicit"],
        vec!["--campaign", "classic-preview", "--restore", "one"],
    ] {
        let args: Vec<_> = args.into_iter().map(OsString::from).collect();
        let mut o = Options::parse(args.clone())?.unwrap();
        let selected = o.campaign;
        apply(&mut o, &args)?;
        assert_eq!(o.campaign, selected);
    }
    Ok(())
}
