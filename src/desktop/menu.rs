//! Host controls run between guest ticks. A rule change never remounts a save.
use super::*;
use crate::{
    campaign::Campaign,
    ds::{
        art::{Art, Artwork},
        Cartridge,
    },
    field::Minimap,
    settings, End,
};
use mido::mods::browser::{Browser, Pick};
use std::path::PathBuf;
use toml_edit::value;

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Resume,
    Backups,
    Campaign,
    Art,
    Exp,
    Money,
    Resolution,
    Interpolation,
    Fonts,
    Inset,
    Dungeon,
    Window,
    Language,
    Volume,
    Controls,
    Packs,
    Mods,
    Card,
    Session,
}
use Item::{
    Art as Portraits, Backups, Campaign as Rules, Card, Controls, Dungeon, Exp, Fonts, Inset,
    Interpolation, Language, Mods, Money, Packs, Resolution, Resume, Session, Volume, Window,
};
const ROWS: [Item; 19] = [
    Resume,
    Backups,
    Rules,
    Portraits,
    Exp,
    Money,
    Resolution,
    Interpolation,
    Fonts,
    Inset,
    Dungeon,
    Window,
    Language,
    Volume,
    Controls,
    Packs,
    Mods,
    Card,
    Session,
];
const MODES: [&str; 3] = ["auto", "windowed", "fullscreen"];
const LABELS: [&str; 3] = ["Automatic", "Windowed", "Fullscreen"];
fn mode(o: &Options) -> usize {
    if o.fullscreen {
        2
    } else {
        usize::from(o.windowed)
    }
}
fn label(c: Campaign) -> &'static str {
    if c == Campaign::Redux {
        "Redux"
    } else {
        "Classic preview"
    }
}
fn art_name(a: Art) -> &'static str {
    if a == Art::Ds {
        "Nintendo DS"
    } else {
        "Redux"
    }
}
fn step(v: u32, by: i32, n: u32) -> u32 {
    1 + (v as i32 - 1 + by).rem_euclid(n as i32) as u32
}

impl Item {
    fn bypassed(self, o: &Options) -> bool {
        o.safe_mode && (matches!(self, Mods | Fonts) || (self == Packs && o.textures.is_none()))
    }

    fn slider(self) -> bool {
        !matches!(
            self,
            Resume | Backups | Controls | Card | Packs | Mods | Session
        )
    }
}
mod controls;
mod history;
mod stick;
use stick::Stick;
mod language;
mod packages;
mod textures;
const VISIBLE: usize = 16; // Scrollable lists and dialogs

struct DsPicker {
    browser: Browser,
    return_row: usize,
}

pub struct Menu {
    row: usize,
    root: PathBuf,
    lang: language::Language,
    game: Campaign,
    art: Art,
    volume: u8,
    mute: bool,
    speed: speed::Config,
    pub(crate) minimap: Minimap,
    pub(crate) fit_dungeon: bool,
    pub(crate) interpolation: Option<bool>,
    scale: u32,
    exp: u32,
    money: u32,
    mode: usize,
    cart: bool,
    new_card: bool,
    browser: Option<DsPicker>,
    note: String,
    manager: Option<textures::Manager>,
    mods: Option<packages::Manager>,
    editing_mods: bool,
    history: Option<history::History>,
    controls: Option<controls::Controls>,
    ending: bool,
    pub(crate) end: Option<End>,
}

enum Line {
    Setting(String, String, bool),
    Binding(String, String, &'static str),
}
impl Menu {
    pub fn new(
        o: &Options,
        cart: bool,
        active: Option<&crate::packages::Active>,
        editing_mods: bool,
        direct: bool,
    ) -> Result<Self> {
        Ok(Self {
            row: 0,
            root: o.preferences_dir()?,
            lang: language::Language::new(&o.menu_language),
            game: o.campaign,
            art: o.art,
            volume: o.volume,
            mute: o.mute,
            speed: o.speed,
            minimap: o.minimap,
            fit_dungeon: o.fit_dungeon,
            interpolation: direct.then_some(o.interpolation),
            scale: o.resolution,
            exp: o.boost.exp,
            money: o.boost.macca,
            mode: mode(o),
            cart,
            new_card: false,
            browser: None,
            note: String::new(),
            manager: None,
            mods: active.map(packages::Manager::new),
            editing_mods,
            history: None,
            controls: None,
            ending: false,
            end: None,
        })
    }
    fn rows(&self, o: &Options, art: &Artwork, pad: Option<&Gamepad>) -> Vec<Line> {
        if self.editing_mods {
            return self.mods.as_ref().unwrap().rows(&self.lang);
        }
        if self.ending {
            let t = |label| Line::Setting(self.lang.text(label), String::new(), false);
            let mut rows = vec![t(mido::i18n::CANCEL)];
            if can_restart(o) {
                rows.push(Line::Setting(
                    self.lang.text(mido::i18n::APPLY_AND_RESTART),
                    self.lang.text(label(self.game)),
                    false,
                ));
            }
            rows.push(t(mido::i18n::QUIT_GAME));
            return rows;
        }
        if let Some(c) = &self.controls {
            return c.rows(&self.lang, pad, self.speed);
        }
        if let Some(h) = &self.history {
            return h.rows(&self.lang);
        }
        if let Some(m) = &self.manager {
            return m.rows(art, &self.lang);
        }
        if let Some(picker) = &self.browser {
            return picker
                .browser
                .rows()
                .into_iter()
                .map(|(k, v)| Line::Setting(self.lang.path(&k), v, false))
                .collect();
        }
        ROWS.iter()
            .map(|i| {
                let (name, val, later) = match *i {
                    Session => (session_label(o), String::new(), false),
                    Resume => ("Resume", String::new(), false),
                    Backups => (
                        mido::i18n::SAVE_BACKUPS,
                        self.lang.text(label(o.campaign)),
                        false,
                    ),
                    Rules => ("Campaign", label(self.game).into(), self.game != o.campaign),
                    Portraits => (
                        "Artwork",
                        art_name(self.art).into(),
                        self.art != art.current(),
                    ),
                    Exp => (
                        "Battle EXP",
                        format!("{}×", self.exp),
                        self.exp != o.boost.exp,
                    ),
                    Money => (
                        "Battle Macca",
                        format!("{}×", self.money),
                        self.money != o.boost.macca,
                    ),
                    Resolution => (
                        "Internal resolution",
                        format!("{}×", self.scale),
                        self.scale != o.resolution,
                    ),
                    Interpolation => (
                        mido::i18n::FRAME_INTERPOLATION,
                        match self.interpolation {
                            Some(true) => "On",
                            Some(false) => "Off",
                            None => "Unavailable",
                        }
                        .into(),
                        false,
                    ),
                    Fonts => (
                        "Game fonts",
                        if art.font_enabled() {
                            "HD"
                        } else {
                            "Game or pack"
                        }
                        .into(),
                        false,
                    ),
                    Inset => (
                        "Minimap",
                        match self.minimap {
                            Minimap::Nearby => "Nearby",
                            Minimap::Overview => "Overview",
                            Minimap::Off => "Off",
                        }
                        .into(),
                        false,
                    ),
                    Dungeon => (
                        "Dungeon view",
                        if self.fit_dungeon {
                            "Fit window"
                        } else {
                            "Original 5:3"
                        }
                        .into(),
                        false,
                    ),
                    Window => (
                        "Window mode",
                        LABELS[self.mode].into(),
                        self.mode != mode(o),
                    ),
                    Language => ("Menu language", self.lang.label().to_owned(), false),
                    Volume if self.mute => ("Volume", self.lang.text(mido::i18n::MUTED), false),
                    Volume => ("Volume", format!("{}%", self.volume), false),
                    Controls => (
                        "Controls & fast-forward",
                        format!(
                            "{}   {}",
                            self.speed.rate.label(),
                            self.lang.text(self.speed.mode())
                        ),
                        false,
                    ),
                    Mods => (
                        mido::i18n::IV_MOD_PACKAGES,
                        self.mods.as_ref().map_or_else(
                            || mido::i18n::OFF.to_string(),
                            packages::Manager::summary,
                        ),
                        false,
                    ),
                    Packs => ("Texture packs", art.pack_status().to_owned(), false),
                    Card => (
                        "Original DS game",
                        if self.cart {
                            "Verified"
                        } else {
                            "Not selected"
                        }
                        .into(),
                        self.new_card,
                    ),
                };
                let val = if i.bypassed(o) { "Safe mode" } else { &val };
                Line::Setting(self.lang.text(name), self.lang.text(val), later)
            })
            .collect()
    }
    fn hint(&self, o: &Options, art: &Artwork) -> String {
        if self.editing_mods {
            let packages = self.mods.as_ref().unwrap();
            return if self.note.is_empty() {
                packages.hint(self.row, &self.lang)
            } else {
                packages.error(&self.note, &self.lang)
            };
        }
        if !self.note.is_empty() {
            return self.lang.text(&self.note);
        }
        if self.ending {
            return self.lang.text(mido::i18n::UNSAVED_PROGRESS_WILL_BE_LOST);
        }
        if let Some(h) = &self.history {
            return h.hint(self.row, &self.lang);
        }
        if let Some(c) = &self.controls {
            return self.lang.text(c.hint(self.row));
        }
        if let Some(m) = &self.manager {
            return m.hint(self.row, art, &self.lang);
        }
        if let Some(picker) = &self.browser {
            return match picker.browser.hint() {
                mido::i18n::MOD_EMPTY | mido::i18n::MOD_BROWSE_HINT => self
                    .lang
                    .text("Select your untrimmed US .nds for Classic preview and DS artwork."),
                path => self.lang.path(path),
            };
        }
        self.lang.text(match ROWS[self.row] {
            item if item.bypassed(o) => "Restart without --safe-mode to use installed mods.",
            Session if can_restart(o) => {
                "Restart to apply settings or quit the game. Save your progress first."
            }
            Session => mido::i18n::UNSAVED_PROGRESS_WILL_BE_LOST,
            Resume => "Return to the game.",
            Backups => "Back up or restore the current campaign without changing the other one.",
            Rules if o.campaign_locked() => {
                "This profile is locked to the campaign selected at launch."
            }
            Rules => "Classic preview uses selected DS rules. Each campaign has its own saves.",
            Portraits => "DS changes the hero’s face, some portraits and icons. Campaign rules stay the same.",
            Exp => "Scale battle EXP for the protagonist, party and reserves.",
            Money => "Scale battle winnings. Shop prices and treasure stay the same.",
            Resolution => "Higher values improve 3D detail and increase GPU usage.",
            Interpolation if self.interpolation.is_none() => "Frame interpolation requires shared Vulkan.",
            Interpolation => "Smooth camera, battle and menu motion. Uses more GPU power.",
            Fonts => "HD overrides matching font textures. Use Vulkan and 2× resolution or higher.",
            Inset => "Choose the walking view in immersive mode. You can still open the full map.",
            Dungeon => "Fit the dungeon to the window in immersive mode. Battles and menus stay at 5:3.",
            Window => "Automatic uses fullscreen on Steam Deck or in Big Picture.",
            Language => "Only changes System Config. For game text, use a translation mod.",
            Volume => mido::i18n::LEFT_RIGHT_ADJUST_ENTER_MUTE,
            Controls => "Remap controls or scroll to Fast-forward to change speed and activation.",
            Mods => "Install translation and file mods, change load order or remove packages.",
            Packs => "Install, update or remove packs and choose which textures to use.",
            Card if crate::options::launcher().is_some() => {
                "Choose your original US .nds in RecompLauncher Setup."
            }
            Card => "Select your untrimmed US .nds for Classic preview and DS artwork.",
        })
    }
    fn browse(&mut self) -> Result<()> {
        if crate::options::launcher().is_some() {
            self.note = "Choose your original US .nds in RecompLauncher Setup.".into();
        } else {
            self.browser = Some(DsPicker {
                browser: Browser::open(&self.root, false)?.with_extensions(&["nds"]),
                return_row: self.row,
            });
            self.row = 0;
        }
        Ok(())
    }
    // Resume the requested change only after verifying and saving the file.
    fn pick(&mut self, back: bool) -> Result<bool> {
        let picker = self.browser.as_mut().unwrap();
        let b = &mut picker.browser;
        let pick = if back { b.back()? } else { b.select(self.row)? };
        let resume = match pick {
            Pick::Stay(n) => {
                self.row = n;
                return Ok(false);
            }
            Pick::Open(path) => {
                let path = std::path::absolute(path)?;
                Cartridge::open(&path)?;
                crate::setup::atomic(
                    &self.root,
                    "ds.path",
                    path.to_str().ok_or("Invalid DS path")?,
                )?;
                self.cart = true;
                self.new_card = true;
                let resume = matches!(ROWS[picker.return_row], Rules | Portraits);
                if !resume {
                    self.note =
                        "DS file verified. Choose a campaign or artwork, then restart.".into();
                }
                resume
            }
            Pick::Exit => false,
        };
        self.row = picker.return_row;
        self.browser = None;
        Ok(resume)
    }
    // Only replace a browser or idle list. Never steal a confirmation,
    // an in-flight import, a binding capture or a save restore.
    fn import_package(&mut self, o: &Options, system: &System, path: PathBuf) -> Result<()> {
        if self.ending
            || self.history.is_some()
            || self.controls.is_some()
            || self.browser.is_some()
            || self.manager.as_ref().is_some_and(|m| !m.accepts_drop())
            || self.mods.as_ref().is_some_and(|m| !m.accepts_drop())
        {
            return Ok(());
        }
        if o.safe_mode {
            return Err("Restart without --safe-mode to use installed mods.".into());
        }
        if accessing_saves(system) {
            return Err(mido::i18n::RESUME_TO_FINISH_FILE_ACCESS.into());
        }
        let Some(mods) = self.mods.as_mut().filter(|_| can_restart(o)) else {
            return Err("Launch normally to manage file mods.".into());
        };
        if !(path.is_dir()
            || (path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
                && path.is_file()))
        {
            return Err("Choose a mod ZIP, texture ZIP or texture folder.".into());
        }
        mods.import(&self.root, path)?;
        self.editing_mods = true;
        self.manager = None;
        self.note.clear();
        self.row = 0;
        Ok(())
    }
    fn mod_action(&mut self, o: &Options, back: bool, accept: bool) -> Result<bool> {
        let step = self
            .mods
            .as_mut()
            .unwrap()
            .command(&mut self.row, &self.root, back, accept)?;
        self.mod_step(o, step)
    }
    fn mod_step(&mut self, o: &Options, step: packages::Step) -> Result<bool> {
        match step {
            packages::Step::Textures(path) => {
                if !crate::packs::managed(o) {
                    return Err(
                        "Use a normal launch without --textures or a recording to manage packs."
                            .into(),
                    );
                }
                let mut textures = textures::Manager::open(&self.root)?;
                textures.read(self.root.clone(), path)?;
                self.mods.as_mut().unwrap().reset();
                self.editing_mods = false;
                self.manager = Some(textures);
                self.row = 0;
            }
            packages::Step::Restart => {
                self.end = Some(End::Restart);
                return Ok(true);
            }
            packages::Step::Back => {
                self.editing_mods = false;
                self.row = ROWS.iter().position(|i| *i == Mods).unwrap();
            }
            packages::Step::Stay => (),
        }
        Ok(false)
    }
    fn cancel_end(&mut self) {
        self.ending = false;
        self.row = ROWS.iter().position(|item| *item == Session).unwrap();
    }
    // True closes System Config. Arrows never activate an action row.
    fn edit(
        &mut self,
        by: i32,
        o: &Options,
        art: &mut Artwork,
        system: &mut System,
        audio: Option<&::mido::pacing::Output>,
        bindings: &Bindings,
    ) -> Result<bool> {
        if self.editing_mods {
            return self.mod_action(o, false, by == 0);
        }
        if self.ending {
            if by != 0 {
                return Ok(false);
            }
            if self.row == 0 {
                self.cancel_end();
                return Ok(false);
            }
            self.end = Some(if self.row == 1 && can_restart(o) {
                End::Restart
            } else {
                End::Quit
            });
            return Ok(true);
        }
        if let Some(c) = &mut self.controls {
            c.edit(self.row, by, &mut self.speed, &self.root)?;
            return Ok(false);
        }
        if let Some(h) = &mut self.history {
            if by == 0 {
                self.end = h.choose(&mut self.row)?;
            }
            return Ok(self.end.is_some());
        }
        if let Some(m) = &mut self.manager {
            if by == 0 {
                if let Some(path) = m.choose(&mut self.row, &self.root, art, &mut system.gpu)? {
                    self.import_package(o, system, path)?;
                }
            }
            return Ok(false);
        }
        if self.browser.is_some() && (by != 0 || !self.pick(false)?) {
            return Ok(false);
        }

        let item = ROWS[self.row];
        if !item.slider() && by != 0 {
            return Ok(false);
        }
        if item.bypassed(o) || (item == Rules && o.campaign_locked()) {
            return Ok(false);
        }
        if item == Card || (!self.cart && matches!(item, Rules | Portraits)) {
            self.browse()?;
            return Ok(false);
        }
        let confirm = by == 0;
        let by = if confirm { 1 } else { by };
        match item {
            Resume => return Ok(true),
            Session | Mods | Backups if accessing_saves(system) => {
                self.note = mido::i18n::RESUME_TO_FINISH_FILE_ACCESS.into();
            }
            Session => {
                self.row = 0;
                self.ending = true;
            }
            Backups => {
                if o.replay.is_some() || o.record.is_some() {
                    self.note = "Open backups outside a replay or recording.".into();
                } else {
                    self.history = Some(history::History::open(o.data()?, o.campaign)?);
                    self.row = 0;
                }
            }
            Rules => {
                let ds = self.game == Campaign::Redux;
                settings::set(
                    &self.root,
                    "campaign",
                    value(if ds { "classic-preview" } else { "redux" }),
                )?;
                self.game = if ds {
                    Campaign::ClassicPreview
                } else {
                    Campaign::Redux
                };
            }
            Portraits => {
                let gpu = &mut system.gpu;
                let ds = self.art == Art::Redux;
                if ds && !gpu.draws_on_gpu() {
                    return Err("DS artwork needs Vulkan.".into());
                }
                let next = if ds { Art::Ds } else { Art::Redux };
                settings::set(&self.root, "art", value(if ds { "ds" } else { "redux" }))?;
                if next != art.current() && art.can_switch() && !self.new_card {
                    art.switch(gpu, true, false)?;
                }
                self.art = next;
            }
            Interpolation => {
                if let Some(current) = &mut self.interpolation {
                    settings::set(&self.root, "interpolation", value(!*current))?;
                    *current = !*current;
                }
            }
            Fonts => art.toggle_font(&self.root, &mut system.gpu)?,
            Exp | Money | Resolution => {
                let (field, key, n) = match item {
                    Exp => (&mut self.exp, "exp", 8),
                    Money => (&mut self.money, "macca", 8),
                    _ => (&mut self.scale, "resolution", 4),
                };
                let next = step(*field, by, n);
                settings::set(&self.root, key, value(i64::from(next)))?;
                *field = next;
            }
            Inset => {
                let choices = Minimap::CHOICES;
                let next =
                    choices[(self.minimap as i32 + by).rem_euclid(choices.len() as i32) as usize];
                settings::set(&self.root, "minimap", value(next.key()))?;
                self.minimap = next;
            }
            Dungeon => {
                settings::set(&self.root, "fit_dungeon", value(!self.fit_dungeon))?;
                self.fit_dungeon = !self.fit_dungeon;
            }
            Window => {
                let next = (self.mode as i32 + by).rem_euclid(3) as usize;
                settings::set(&self.root, "window", value(MODES[next]))?;
                self.mode = next;
            }
            Language => {
                let next = self.lang.step(by);
                settings::set(&self.root, "menu_language", value(next))?;
                self.lang = language::Language::new(next);
            }
            Volume if confirm => {
                settings::set(&self.root, "mute", value(!self.mute))?;
                self.mute = !self.mute;
                if let Some(stream) = audio {
                    stream.set_gain(mido::pacing::gain(self.volume, self.mute))?;
                }
            }
            Volume => {
                let next = (i32::from(self.volume) + 10 * by).clamp(0, 100) as u8;
                settings::set(&self.root, "volume", value(i64::from(next)))?;
                if let Some(stream) = audio {
                    stream.set_gain(mido::pacing::gain(next, self.mute))?;
                }
                self.volume = next;
            }
            Controls => {
                self.controls = Some(controls::Controls {
                    bindings: *bindings,
                    mode: controls::Mode::Browse,
                });
                self.row = 0;
            }
            Mods => {
                if !can_restart(o) || self.mods.is_none() {
                    self.note = "Launch normally to manage file mods.".into();
                } else {
                    self.row = 0;
                    self.editing_mods = true;
                }
            }
            Packs => {
                if !crate::packs::managed(o) {
                    self.note =
                        "Use a normal launch without --textures or a recording to manage packs."
                            .into();
                } else {
                    self.manager = Some(textures::Manager::open(&self.root)?);
                    self.row = 0;
                }
            }
            Card => unreachable!(),
        }
        Ok(false)
    }
}
fn can_restart(o: &Options) -> bool {
    o.record.is_none() && o.replay.is_none()
}
fn session_label(o: &Options) -> &'static str {
    if can_restart(o) {
        "Restart or quit"
    } else {
        mido::i18n::QUIT_GAME
    }
}
// The guest is paused through the whole confirmation. Leave any in-flight
// archive operation to finish before allowing a snapshot or closing the game.
fn accessing_saves(system: &System) -> bool {
    use zakuro_core::services::fs::FileBacking;
    system.services.fs.files.values().any(|f|matches!(&f.backing,FileBacking::Host(path) if path.extension().is_some_and(|s|s=="sav")))
}
mod draw;
mod first_run;
pub(crate) use first_run::pick_game;
fn navigation(ev: Event, stick: &mut Stick, pad: Option<&Gamepad>) -> Option<Action> {
    use Action::*;
    Some(match ev {
        Event::Quit { .. } => Quit,
        Event::Window {
            win_event: sdl3::event::WindowEvent::FocusGained,
            ..
        }
        | Event::GamepadAdded { .. }
        | Event::GamepadRemoved { .. } => {
            *stick = Stick::new(pad);
            Refresh
        }
        Event::Window { .. } => Refresh,
        Event::GamepadAxisMotion {
            axis: Axis::LeftX | Axis::LeftY,
            ..
        } => return stick.motion(pad),
        Event::KeyDown {
            keycode: Some(k),
            repeat,
            ..
        } => match k {
            Keycode::Up => Move(-1),
            Keycode::Down => Move(1),
            Keycode::Left => Edit(-1),
            Keycode::Right => Edit(1),
            _ if repeat => return None,
            Keycode::Return => Edit(0),
            Keycode::Escape => Back,
            Keycode::F6 => Close,
            Keycode::F10 => Quit,
            _ => return None,
        },
        Event::GamepadButtonDown { button, .. } => match button {
            Button::DPadUp => Move(-1),
            Button::DPadDown => Move(1),
            Button::DPadLeft => Edit(-1),
            Button::DPadRight => Edit(1),
            Button::South => Edit(0),
            Button::East => Back,
            Button::Start => Close,
            _ => return None,
        },
        Event::MouseButtonDown {
            mouse_btn: sdl3::mouse::MouseButton::Left,
            x,
            y,
            ..
        } => Point(x, y),
        Event::MouseButtonDown {
            mouse_btn: sdl3::mouse::MouseButton::Right,
            ..
        } => Back,
        Event::MouseWheel { integer_y, .. } if integer_y != 0 => Move(-integer_y.signum()),
        _ => return None,
    })
}

fn point_row(size: (u32, u32), x: f32, y: f32, n: usize) -> Option<(usize, f32)> {
    let (left, top, k) = viewport(size);
    let (x, y) = ((x - left) * 3. / k, (y - top) * 3. / k);
    let top = draw::first_row(n);
    let step = draw::step(n);
    if !(61.0..1139.).contains(&x) || !(top as f32..(top + n * step) as f32).contains(&y) {
        return None;
    }
    Some(((y as usize - top) / step, x))
}
enum Action {
    Move(i32),
    Edit(i32),
    Point(f32, f32),
    Back,
    Close,
    Quit,
    Refresh,
}
impl Desktop {
    pub fn pause(
        &mut self,
        m: &mut Menu,
        o: &Options,
        s: &mut System,
        art: &mut Artwork,
    ) -> Result<bool> {
        if let Some(stream) = &self.audio {
            stream.pause()?;
            stream.clear()?;
            pacing::set_frequency(stream, 1.)?;
        }
        self.playback.suspend();
        m.note.clear();
        if let Some(path) = self.dropped.take() {
            if let Err(e) = m.import_package(o, s, path) {
                m.note = e.to_string();
            }
        }
        if !m.new_card {
            m.art = art.current();
        }
        let result = self.settings_loop(m, o, s, art);
        self.fast.config = m.speed;
        self.deadline = None;
        self.cadence.pending = 0;
        self.cadence.recovery = std::time::Duration::ZERO;
        self.release_inputs();
        result
    }
    fn settings_loop(
        &mut self,
        m: &mut Menu,
        o: &Options,
        s: &mut System,
        art: &mut Artwork,
    ) -> Result<bool> {
        let creator = self.canvas.texture_creator();
        let mut panel = draw::Panel::new(&creator, s.title.as_ref(), self.canvas.output_size()?)?;
        let mut redraw = true;
        let mut offset = 0usize;
        let mut displayed = 0;
        let mut stick = Stick::new(self.pad.as_ref());
        let mut updated = Instant::now();
        loop {
            if m.editing_mods {
                if let Some(result) = m.mods.as_mut().unwrap().poll(&m.root, &mut m.row) {
                    m.note = result
                        .and_then(|step| m.mod_step(o, step))
                        .err()
                        .map(|e| e.to_string())
                        .unwrap_or_default();
                    redraw = true;
                }
            }
            if let Some(result) = m.manager.as_mut().and_then(textures::Manager::poll) {
                m.note = result.err().map(|e| e.to_string()).unwrap_or_default();
                m.row = 0;
                redraw = true;
            }
            if updated.elapsed().as_millis() >= 150
                && m.manager.as_ref().is_some_and(textures::Manager::reading)
            {
                redraw = true;
            }
            let output = self.canvas.output_size()?;
            if panel.resized(output) {
                panel = draw::Panel::new(&creator, s.title.as_ref(), output)?;
                redraw = true;
            }
            if redraw {
                updated = Instant::now();
                let title = if m.editing_mods {
                    m.mods.as_ref().unwrap().title()
                } else if m.ending {
                    session_label(o)
                } else if m.controls.is_some() {
                    controls::TITLE
                } else if let Some(h) = &m.history {
                    h.title()
                } else if let Some(manager) = &m.manager {
                    manager.title()
                } else if m.browser.is_some() {
                    "SELECT DS GAME"
                } else {
                    "SYSTEM CONFIG"
                };
                let status = if m.controls.is_some() {
                    format!("{} / {}", m.row + 1, controls::ROWS)
                } else {
                    crate::retro::status()
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            m.lang.status(label(o.campaign), art_name(art.current()))
                        })
                };
                let rows = m.rows(o, art, self.pad.as_ref());
                displayed = if title == "SYSTEM CONFIG" {
                    rows.len()
                } else {
                    rows.len().min(VISIBLE)
                };
                offset = offset
                    .min(rows.len() - displayed)
                    .min(m.row)
                    .max((m.row + 1).saturating_sub(displayed));
                let visible = &rows[offset..offset + displayed];
                panel.present(
                    &mut self.canvas,
                    &m.lang,
                    title,
                    &status,
                    visible,
                    m.row - offset,
                    &m.hint(o, art),
                )?;
                redraw = false;
            }
            let Some(ev) = self.events.poll_event() else {
                self.focus.waiting_for_keys(self.canvas.window());
                std::thread::sleep(std::time::Duration::from_millis(12));
                continue;
            };
            if let Event::DropFile {
                window_id,
                filename,
                ..
            } = ev
            {
                if window_id == self.canvas.window().id() {
                    if let Err(e) = m.import_package(o, s, filename.into()) {
                        m.note = e.to_string();
                    }
                    redraw = true;
                }
                continue;
            }
            if !self.focus.accepts(self.canvas.window(), &ev) {
                continue;
            }
            use Action::*;
            if let Some(c) = &mut m.controls {
                if c.mode == controls::Mode::Capture
                    && matches!(ev, Event::GamepadAxisMotion { .. })
                {
                    stick = Stick::new(self.pad.as_ref());
                    continue;
                }
                match c.capture(&ev, m.row, &m.root) {
                    Ok(false) => (),
                    result => {
                        m.note = result.err().map(|e| e.to_string()).unwrap_or_default();
                        redraw = true;
                        continue;
                    }
                }
            }
            if matches!(
                ev,
                Event::GamepadAdded { .. } | Event::GamepadRemoved { .. }
            ) {
                self.connect();
            }
            let Some(command) = navigation(ev, &mut stick, self.pad.as_ref()) else {
                continue;
            };
            redraw = true;
            if matches!(command, Refresh) {
                continue;
            }
            m.note.clear();
            let action = match command {
                Point(x, y) => {
                    let Some((index, x)) = point_row(self.canvas.window().size(), x, y, displayed)
                    else {
                        continue;
                    };
                    let row = offset + index;
                    if row != m.row {
                        if let Some(c) = &mut m.controls {
                            c.mode = controls::Mode::Browse;
                        }
                    }
                    m.row = row;
                    if m.controls.is_some() && controls::slider(row) {
                        if x < 805. {
                            continue;
                        }
                        Edit(if x < 962. { -1 } else { 1 })
                    } else if m.editing_mods
                        || m.ending
                        || m.controls.is_some()
                        || m.browser.is_some()
                        || m.manager.is_some()
                        || m.history.is_some()
                        || !ROWS[m.row].slider()
                        || (ROWS[m.row] == Volume && x < 805.)
                    {
                        Edit(0)
                    } else if x >= 805. {
                        Edit(if x < 962. { -1 } else { 1 })
                    } else {
                        continue;
                    }
                }
                other => other,
            };
            let changed = match action {
                Quit => return Ok(false),
                Close => {
                    if let Some(c) = m.controls.take() {
                        self.bindings = c.bindings;
                    }
                    if m.editing_mods {
                        m.mods.as_mut().unwrap().reset();
                        m.editing_mods = false;
                    }
                    m.ending = false;
                    m.manager = None;
                    m.history = None;
                    m.browser = None;
                    m.row = 0;
                    return Ok(true);
                }
                Back if m.editing_mods => m.mod_action(o, true, false),
                Back if m.ending => {
                    m.cancel_end();
                    Ok(false)
                }
                Back if m.controls.is_some() => {
                    let c = m.controls.take().unwrap();
                    if c.mode == controls::Mode::Reset {
                        m.controls = Some(controls::Controls {
                            mode: controls::Mode::Browse,
                            ..c
                        });
                    } else {
                        self.bindings = c.bindings;
                        m.row = ROWS.iter().position(|i| *i == Controls).unwrap();
                    }
                    Ok(false)
                }
                Back if m.history.is_some() => {
                    m.history.as_mut().unwrap().back(&mut m.row).map(|exit| {
                        if exit {
                            m.history = None;
                            m.row = ROWS.iter().position(|item| *item == Backups).unwrap();
                        }
                        false
                    })
                }
                Back if m.manager.is_some() => {
                    m.manager.as_mut().unwrap().back(&mut m.row).map(|exit| {
                        if exit {
                            m.manager = None;
                            m.row = ROWS.iter().position(|item| *item == Packs).unwrap();
                        }
                        false
                    })
                }
                Back if m.browser.is_some() => m.pick(true).map(|_| false),
                Back => return Ok(true),
                Move(by) => {
                    if let Some(c) = &mut m.controls {
                        c.mode = controls::Mode::Browse;
                    }
                    m.row = (m.row as i32 + by)
                        .rem_euclid(m.rows(o, art, self.pad.as_ref()).len() as i32)
                        as usize;
                    continue;
                }
                Edit(by) => m.edit(by, o, art, s, self.audio.as_ref(), &self.bindings),
                _ => continue,
            };
            match changed {
                Ok(true) => return Ok(m.end.is_none()),
                Ok(false) => (),
                Err(e) => m.note = e.to_string(),
            }
        }
    }
}
