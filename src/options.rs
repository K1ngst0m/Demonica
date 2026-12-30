use crate::campaign::Campaign;
use crate::ds::art::Art;
use mido::Result;
use std::{collections::BTreeSet, env, path::PathBuf};

const HELP: &str = "Demonica · Strange Journey Redux (USA)
  --diagnose   Save a local support ZIP for this run. Use --logs to open the reports folder.
  --game PATH        Decrypted AJ9E .3ds, .cci or .cia
  --data PATH        Campaign profile (includes user saves)
  --campaign NAME    redux (default) or classic-preview (partial DS rules only)
  --ds PATH          Read-only USA BMTE .nds required for DS features
  --art NAME         redux (default) or ds (selected portraits and icons, Vulkan)
                     F8 / left stick click swaps with --ds during play
  --exp 1..8         Battle EXP multiplier, including reserves (default 1)
  --macca 1..8       Battle Macca multiplier (default 1)
  --retroachievements   Enable RetroAchievements for vanilla Redux (casual)
  --ra-login         Sign in using two lines on standard input, then enable
  --ra-logout        Remove this profile's remembered sign-in
  --verify           Verify the game and exit without writing
  --prepare          Set up this profile for RecompLauncher
  --backup           Back up all slots of the selected campaign
  --list-backups     Show backup IDs and slot previews
  --restore ID       Restore all slots and keep a backup of the current files
  --resolution 1..4  Internal rendering scale (default 2)
  --interpolation    Smooth motion on shared Vulkan (default in live play)
  --no-interpolation Keep the original motion even if enabled in settings
  --mod PATH         With --prepare, install a Mido API 1 ZIP
  --with-mods        Use installed packages during a diagnostic run
  --manage-mods      Open Mod packages before playing
  --safe-mode        Skip installed mods, packs, HD text and loose file overrides
  --hd-font          Use HD game fonts and HUD artwork (Vulkan)
  --replay-pack      Benchmark an enabled library pack in an isolated replay profile
  --textures PATH    Texture folder (F7 toggles). With --prepare, install ZIP or folder
  --fullscreen       Open fullscreen
  --windowed         Open in a window
                     F6 / LT + Start opens settings
  --mute | --unmute   Override saved playback mute for this session
  --volume 0..100    Playback volume (default 100)
  --aspect RATIO     Initial window or export size (5:3, 16:10, 16:9, 21:9)
  --layout NAME      immersive, navigation or visor
  --minimap NAME     nearby, overview or off in immersive mode
                     Left Shift / right stick up holds 2x speed
                     M / RT expands the map
                     Tab / LT peeks at touch, F10 quits
  --console          Reference view of both unmodified screens
  --headless         Run a fixed number of frames without SDL
  --frames N         Stop after guest tick N
  --raw-replay PATH  Replay raw HID input
  --take-over N      Start live play on tick N after fast replay from boot
  --record PATH      Record raw HID input to a new file
  --dump N,N,...     Save selected frames as PNG in data/captures
  --dump-lcd         Also keep source LCDs with headless snapshots
  --video-out FILE   Export a lossless MKV with stereo audio via ffmpeg (headless replay)
  --video-start N    First frame to export (inclusive)
  --trace            Write trace.tsv and hash the audio stream";

#[derive(Debug, Default)]
pub struct Options {
    pub saves: Option<crate::backups::Command>,
    pub boost: crate::boost::Boost,
    pub speed: crate::desktop::speed::Config,
    pub effects: crate::display::Effects,
    pub anisotropy: bool,
    pub campaign: Campaign,
    pub campaign_explicit: bool,
    pub art: Art,
    pub ds: Option<PathBuf>,
    pub size: (u32, u32),
    pub fit_dungeon: bool,
    pub layout: crate::field::Style,
    pub minimap: crate::field::Minimap,
    pub video: Option<PathBuf>,
    pub video_start: u64,
    pub take_over: Option<u64>,
    pub game: Option<PathBuf>,
    pub data: Option<PathBuf>,
    pub resolution: u32,
    pub interpolation: bool,
    pub console: bool,
    pub verify: bool,
    pub prepare: bool,
    pub trace: bool,
    pub ra: crate::retro::Mode,
    pub headless: bool,
    pub fullscreen: bool,
    pub windowed: bool,
    pub volume: u8,
    pub mute: bool,
    pub menu_language: String,
    pub replay: Option<PathBuf>,
    pub record: Option<PathBuf>,
    pub package: Option<PathBuf>,
    pub with_mods: bool,
    pub manage_mods: bool,
    pub safe_mode: bool,
    pub hd_font: bool,
    pub textures: Option<PathBuf>,
    pub replay_pack: bool,
    pub frames: u64,
    pub dump_lcd: bool,
    pub dump: BTreeSet<u64>,
}
impl Options {
    pub fn parse(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Option<Self>> {
        let mut args = args.into_iter();
        let mut o = Self {
            resolution: 2,
            size: (1200, 720),
            fit_dungeon: true,
            volume: 100,
            frames: u64::MAX,
            ..Self::default()
        };
        while let Some(arg) = args.next() {
            let text = arg.to_str().ok_or("Invalid option")?;
            let (key, val) = text
                .split_once('=')
                .map_or((text, None), |(k, v)| (k, Some(v)));
            let mut value = || -> Result<std::ffi::OsString> {
                val.map(Into::into)
                    .or_else(|| args.next())
                    .filter(|x| !x.is_empty() && !x.to_string_lossy().starts_with("--"))
                    .ok_or_else(|| format!("Missing value for {key}").into())
            };
            match key {
                "--aspect" => {
                    o.size = match value()?.to_str() {
                        Some("5:3") => (1200, 720),
                        Some("16:10") => (1200, 750),
                        Some("16:9") => (1280, 720),
                        Some("21:9") => (1680, 720),
                        _ => return Err("Use --aspect 5:3, 16:10, 16:9 or 21:9".into()),
                    }
                }
                "--layout" => o.layout = value()?.to_string_lossy().parse()?,
                "--minimap" => o.minimap = value()?.to_string_lossy().parse()?,
                "--video-out" => o.video = Some(value()?.into()),
                "--video-start" => o.video_start = value()?.to_string_lossy().parse()?,
                "--exp" | "--macca" => {
                    let factor = value()?
                        .to_string_lossy()
                        .parse::<u32>()
                        .ok()
                        .filter(|n| (1..=8).contains(n))
                        .ok_or_else(|| format!("Use {key} with an integer from 1 to 8"))?;
                    if key == "--exp" {
                        o.boost.exp = factor;
                    } else {
                        o.boost.macca = factor;
                    }
                }
                "--campaign" => {
                    o.campaign = value()?.to_string_lossy().parse()?;
                    o.campaign_explicit = true;
                }
                "--art" => o.art = value()?.to_string_lossy().parse()?,
                "--ds" => o.ds = Some(value()?.into()),
                "--game" => o.game = Some(value()?.into()),
                "--data" => o.data = Some(value()?.into()),
                "--mod" => o.package = Some(value()?.into()),
                "--hd-font" => o.hd_font = true,
                "--replay-pack" => o.replay_pack = true,
                "--textures" => o.textures = Some(value()?.into()),
                "--backup" | "--list-backups" | "--restore" => {
                    use crate::backups::Command;
                    if o.saves.is_some() {
                        return Err("Choose only one save operation".into());
                    }
                    o.saves = Some(match key {
                        "--restore" => Command::Restore(value()?.to_string_lossy().into_owned()),
                        _ if val.is_some() => {
                            return Err(format!("Unexpected argument to {key}").into())
                        }
                        "--backup" => Command::Create,
                        _ => Command::List,
                    });
                }
                "--raw-replay" => o.replay = Some(value()?.into()),
                "--take-over" => o.take_over = Some(value()?.to_string_lossy().parse()?),
                "--record" => o.record = Some(value()?.into()),
                "--frames" => o.frames = value()?.to_string_lossy().parse()?,
                "--resolution" => o.resolution = value()?.to_string_lossy().parse()?,
                "--dump" => {
                    o.dump = value()?
                        .to_string_lossy()
                        .split(',')
                        .map(str::parse)
                        .collect::<std::result::Result<_, _>>()?
                }
                _ if val.is_some() => return Err(format!("Unexpected argument to {key}").into()),
                "--interpolation" => o.interpolation = true,
                "--no-interpolation" => o.interpolation = false,
                "--manage-mods" => o.manage_mods = true,
                "--safe-mode" => o.safe_mode = true,
                "--with-mods" => o.with_mods = true,
                "--retroachievements" => o.ra = crate::retro::Mode::Play,
                "--ra-login" => o.ra = crate::retro::Mode::Login,
                "--ra-logout" => o.ra = crate::retro::Mode::Logout,
                "--verify" => o.verify = true,
                "--prepare" => o.prepare = true,
                "--headless" => o.headless = true,
                "--dump-lcd" => o.dump_lcd = true,
                "--fullscreen" => {
                    o.fullscreen = true;
                    o.windowed = false;
                }
                "--windowed" => {
                    o.windowed = true;
                    o.fullscreen = false;
                }
                "--mute" => o.mute = true,
                "--unmute" => o.mute = false,
                "--volume" => o.volume = value()?.to_string_lossy().parse()?,
                "--console" => o.console = true,
                "--trace" => o.trace = true,
                "--help" | "-h" => {
                    println!("{HELP}");
                    return Ok(None);
                }
                _ => return Err(format!("Unknown option {key}. See --help").into()),
            }
        }
        if o.package.is_some() && !o.prepare {
            return Err("Use --mod with --prepare".into());
        }
        if o.manage_mods
            && (!o.use_packages()
                || o.with_mods
                || o.prepare
                || o.verify
                || o.record.is_some()
                || o.saves.is_some())
        {
            return Err("--manage-mods requires a normal interactive launch".into());
        }
        if o.safe_mode && (o.with_mods || o.prepare) {
            return Err("Choose either safe mode or mod loading".into());
        }
        if o.replay_pack
            && (o.replay.is_none()
                || o.data.is_none()
                || o.frames == u64::MAX
                || o.safe_mode
                || o.console
                || o.textures.is_some()
                || o.prepare
                || o.take_over.is_some())
        {
            return Err("--replay-pack requires a bounded --raw-replay with isolated --data and no other texture source".into());
        }
        if o.volume > 100 {
            return Err("Use --volume 0..100".into());
        }
        if !(1..=4).contains(&o.resolution) {
            return Err("Use --resolution 1..4".into());
        }
        if (o.headless && o.frames == u64::MAX) || o.frames == 0 {
            return Err("Specify a positive --frames count for headless runs".into());
        }
        if o.dump.iter().any(|&f| f == 0 || f > o.frames) {
            return Err("Capture outside the requested frame range".into());
        }
        if o.take_over
            .is_some_and(|f| f == 0 || f > o.frames || o.headless || o.replay.is_none())
        {
            return Err("--take-over requires a desktop replay and valid tick".into());
        }
        if o.record.is_some() && (o.headless || (o.replay.is_some() && o.take_over.is_none())) {
            return Err("--record requires live input".into());
        }
        if o.video.is_some() && (!o.headless || o.replay.is_none() || o.video_start > o.frames)
            || (o.video.is_none() && o.video_start > 0)
        {
            return Err("Video output needs a headless replay and valid frame range".into());
        }
        if o.art == Art::Ds && o.ds.is_none() {
            return Err(
                "DS portraits require your USA copy of Strange Journey via --ds PATH".into(),
            );
        }
        if o.hd_font && o.safe_mode {
            return Err("HD text is disabled in safe mode".into());
        }
        if o.console {
            o.interpolation = false;
        }
        if o.console && (o.hd_font || o.textures.is_some() || o.art == Art::Ds) {
            return Err("--console uses original textures".into());
        }
        if o.saves.is_some()
            && (o.verify || o.prepare || o.headless || o.replay.is_some() || o.record.is_some())
        {
            return Err("Run save operations separately from setup, recording or replay".into());
        }
        if o.saves.is_none() && o.campaign == Campaign::ClassicPreview && o.ds.is_none() {
            return Err("Classic preview requires your own USA Strange Journey --ds PATH".into());
        }
        if o.prepare && o.verify {
            return Err("Choose --verify or --prepare".into());
        }
        Ok(Some(o))
    }
    pub fn open_fullscreen(&self) -> bool {
        // Resolve Auto at window creation. Saving settings in Big Picture must
        // not make the next desktop launch fullscreen.
        self.fullscreen_for(
            env::var("RECOMPLAUNCHER_MODE").ok().as_deref(),
            mido::pacing::steam_deck(),
        )
    }

    fn fullscreen_for(&self, mode: Option<&str>, deck: bool) -> bool {
        self.fullscreen || (!self.windowed && (deck || mode == Some("bigpicture")))
    }

    // A restart reuses the launch arguments. Changing the preference in
    // either case would switch a different profile on its next launch.
    pub fn campaign_locked(&self) -> bool {
        self.data.is_some() || self.campaign_explicit
    }

    pub fn needs_ds(&self) -> bool {
        self.campaign == Campaign::ClassicPreview || self.art == Art::Ds
    }

    // A flag such as --safe-mode should not force players to supply the
    // cartridge again. Keep automated jobs and launcher setup noninteractive.
    pub fn use_saved_game(&self) -> bool {
        self.game.is_none() && self.can_prompt() && launcher().is_none()
    }

    pub fn can_prompt(&self) -> bool {
        !self.campaign_locked()
            && !self.prepare
            && !self.verify
            && self.saves.is_none()
            && !self.headless
            && !self.console
            && self.replay.is_none()
            && self.record.is_none()
            && self.frames == u64::MAX
    }
    pub fn use_packages(&self) -> bool {
        !self.safe_mode
            && (self.with_mods || (!self.headless && self.replay.is_none() && !self.console))
    }
    pub fn preferences_dir(&self) -> Result<PathBuf> {
        if let Some(data) = &self.data {
            return Ok(data.clone());
        }
        if let Some(root) = launcher() {
            return Ok(root);
        }
        Self::standalone_root()
    }
    pub fn data(&self) -> Result<PathBuf> {
        // Preserve explicit --data as a single, checked profile. In the launcher
        // the existing Redux path stays in place, even after adding a DS game.
        if let Some(data) = &self.data {
            return Ok(data.clone());
        }
        if let Some(root) = launcher() {
            return self.campaign.launcher_dir(root);
        }
        Ok(Self::standalone_root()?.join(self.campaign.id()))
    }
    pub(crate) fn standalone_root() -> Result<PathBuf> {
        // Keep the existing macOS location for installed profiles.
        let base = if cfg!(target_os = "macos") {
            env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .or_else(|| {
                    env::var_os("HOME")
                        .filter(|h| !h.is_empty())
                        .map(|h| PathBuf::from(h).join(".local/share"))
                })
        } else {
            mido::profile::data_root()
        };
        Ok(base.ok_or("Specify --data")?.join("demonica"))
    }
}

pub use mido::profile::launcher;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_window_mode_follows_the_launch_session() {
        let auto = Options::default();
        assert!(auto.fullscreen_for(Some("bigpicture"), false));
        assert!(!auto.fullscreen_for(Some("desktop"), false));
        assert!(!auto.fullscreen_for(None, false));
        assert!(auto.fullscreen_for(None, true));
        let window = Options::parse(["--windowed".into()]).unwrap().unwrap();
        assert!(!window.fullscreen_for(Some("bigpicture"), true));
        let full = Options::parse(["--fullscreen".into()]).unwrap().unwrap();
        assert!(full.fullscreen_for(Some("desktop"), false));
    }

    #[test]
    fn invalid_jobs_do_not_open_a_profile() {
        for bad in [
            "--art ds",
            "--art ds --ds x --console",
            "--art other",
            "--campaign classic",
            "--campaign classic-preview",
            "--campaign unknown --ds x",
            "--frames 0",
            "--headless",
            "--data --game a",
            "--resolution 5",
            "--volume 101",
            "--exp 0",
            "--exp 9",
            "--macca -1",
            "--macca 2.5",
            "--exp --macca 2",
            "--dump 2 --frames 1",
            "--record a --raw-replay b",
            "--console --textures abc",
            "--console --hd-font",
            "--safe-mode --hd-font",
            "--manage-mods --safe-mode",
            "--manage-mods --headless --frames 10",
            "--manage-mods --replay inputs",
            "--manage-mods --console",
            "--manage-mods --record inputs",
            "--manage-mods --with-mods",
            "--manage-mods --prepare",
            "--manage-mods --verify",
            "--manage-mods --backup",
            "--prepare --verify",
            "--take-over 2",
            "--take-over 21 --frames 20 --raw-replay a",
            "--video-out a",
            "--video-start 3",
        ] {
            assert!(
                Options::parse(bad.split_whitespace().map(Into::into)).is_err(),
                "{bad}"
            );
        }
    }
    #[test]
    fn independent_reward_multipliers() {
        let defaults = Options::parse([]).unwrap().unwrap();
        assert!(defaults.boost.hooks().is_empty());
        for exp in 1..=8 {
            for macca in 1..=8 {
                let args = [
                    format!("--exp={exp}").into(),
                    "--macca".into(),
                    macca.to_string().into(),
                ];
                let options = Options::parse(args).unwrap().unwrap();
                assert_eq!(options.boost, crate::boost::Boost { exp, macca });
                assert_eq!(options.boost.hooks().is_empty(), exp == 1 && macca == 1);
            }
        }
    }

    #[test]
    fn interactive_startup_uses_saved_paths() {
        let parse = |s: &str| {
            Options::parse(s.split_whitespace().map(Into::into))
                .unwrap()
                .unwrap()
        };
        if launcher().is_none() {
            let safe = parse("--safe-mode --windowed");
            assert!(safe.use_saved_game());
            assert!(!safe.use_packages());
        }
        let manage = parse("--manage-mods");
        assert!(manage.manage_mods && manage.use_packages());
        assert_eq!(manage.use_saved_game(), launcher().is_none());
        assert!(!parse("").manage_mods);
        let supplied = parse("--game file.3ds");
        assert!(supplied.can_prompt());
        assert!(!supplied.use_saved_game());
        for flags in [
            "--prepare",
            "--verify",
            "--data private",
            "--campaign redux",
            "--record new",
            "--safe-mode --frames 50",
            "--safe-mode --raw-replay lane",
            "--safe-mode --console",
        ] {
            assert!(!parse(flags).can_prompt(), "{flags}");
        }
    }

    #[test]
    fn launcher_startup_choices_use_the_standalone_paths() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../recomplauncher.json")).unwrap();
        let startup = manifest["settings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"] == "startup")
            .unwrap();
        assert_eq!(startup["in"], "args");
        let choices = startup["choices"].as_array().unwrap();
        assert_eq!(choices.len(), 3);
        for (i, choice) in choices.iter().enumerate() {
            let args = choice["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|arg| arg.as_str().unwrap().into());
            let o = Options::parse(args).unwrap().unwrap();
            assert_eq!(o.manage_mods, i == 1);
            assert_eq!(o.safe_mode, i == 2);
            assert_eq!(o.use_packages(), !o.safe_mode);
            assert!(!o.campaign_locked());
        }
    }

    #[test]
    fn accepts_launcher_arguments() {
        let v = Options::parse(
            ["--prepare", "--game=/my game.3ds", "--data", "save here"].map(Into::into),
        )
        .unwrap()
        .unwrap();
        assert_eq!(v.game, Some(PathBuf::from("/my game.3ds")));
        assert_eq!(v.data().unwrap(), PathBuf::from("save here"));
    }
}
