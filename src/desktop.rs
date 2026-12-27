mod bindings;
use mido::input as focus;
mod map;
use bindings::Bindings;
pub mod menu;
use crate::{view::Layout, Options, Result};
use mido::{
    pacing::{self, Playback},
    presenter,
};
use sdl3::{
    audio::AudioStreamOwner,
    event::Event,
    gamepad::{Axis, Button, Gamepad},
    keyboard::{Keycode, Scancode as Key},
    pixels::{Color, PixelFormat},
    render::{FRect, Texture, TextureCreator, WindowCanvas},
    video::WindowContext,
};
use std::{path::Path, sync::Arc, time::Instant};
use zakuro_core::{
    services::hid::{InputState, PadState as Pad},
    Screen, System,
};

#[derive(Default)]
pub struct Layers<'a> {
    native: bool,
    top: Option<Texture<'a>>,
    bottom: Option<Texture<'a>>,
    orders: Option<Texture<'a>>,
    rims: Vec<(Arc<Vec<u8>>, Option<Texture<'a>>)>,
    composed: Option<presenter::FrameTexture<'a>>,
}

pub(crate) mod speed;
use speed::FastForward;

pub struct Desktop {
    pub canvas: WindowCanvas,
    pub shared: Option<Arc<zakuro_gpu::SharedDevice>>,
    events: sdl3::EventPump,
    audio: Option<AudioStreamOwner>,
    pub(super) playback: Playback,
    pad: Option<Gamepad>,
    pads: Option<sdl3::GamepadSubsystem>,
    deadline: Option<Instant>,
    cadence: pacing::Cadence,
    fifo: bool,
    unpaced: bool,
    fast: FastForward,
    focus: focus::Focus,
    pub settings: bool,
    dropped: Option<std::path::PathBuf>,
    rearm: bool,
    center_stick: bool,
    bindings: Bindings,
    pub switch_art: bool,
    pub switch_pack: bool,
    pub peek: bool,
    pub style: crate::field::Style,
    pub map_open: bool,
    pub map_buttons: bool,
    map_return: crate::desktop_choice::MapReturn,
    trigger: bool,
    consume_back: bool,
    consume_y: bool,
    block_click: bool,
    answer_tap: crate::desktop_choice::AnswerTap,
    lesson_click: crate::desktop_choice::LessonClick,
    selection: crate::desktop_choice::Selection,
    file_click: crate::desktop_choice::FileClick,
    row_click: crate::desktop_choice::RowClick,
    reserve_click: crate::desktop_choice::ReserveClick,
    partner_click: crate::desktop_choice::PartnerClick,
    target_click: crate::desktop_choice::TargetClick,
    strip_click: crate::desktop_choice::StripClick,
    command_click: crate::desktop_choice::CommandClick,
    legend_hold: Option<(u16, u16)>,
    map_tap: crate::desktop_choice::MapTap,
    browse: map::Browse,
    last: Option<Layout>,
    frames: u64,
    shared_frames: u64,
    effects: crate::display::Effects,
    _sdl: sdl3::Sdl,
}
pub(crate) fn viewport(size: (u32, u32)) -> (f32, f32, f32) {
    let dst = presenter::viewport(size, 400. / 240.);
    (dst.x, dst.y, dst.h / 240.)
}

impl Desktop {
    pub fn open(o: &Options, renderer: presenter::Renderer, restarting: bool) -> Result<Self> {
        let sdl = sdl3::init()?;
        let video = sdl.video()?;
        ::mido::support::backend("video", video.current_video_driver());
        let window = |vulkan: bool| -> Result<_> {
            let mut win = video.window("Demonica", o.size.0, o.size.1);
            win.resizable().position_centered().high_pixel_density();
            if vulkan {
                win.vulkan();
            }
            if o.open_fullscreen() {
                win.fullscreen();
            }
            let mut win = win.build()?;
            if let Ok(icon) =
                sdl3::iostream::IOStream::from_bytes(include_bytes!("../scripts/demonica.png"))
                    .and_then(|mut stream| sdl3::surface::Surface::load_png_io(&mut stream))
            {
                win.set_icon(icon);
            }
            Ok(win)
        };
        let (mut canvas, shared) =
            renderer.canvas(video.current_video_driver(), !o.console, window)?;
        let mut fifo = false;
        let unpaced = o.replay.is_some()
            && o.frames != u64::MAX
            && o.take_over.is_none()
            && std::env::var_os("DEMONICA_UNPACED").as_deref() == Some("1".as_ref());
        let mut cadence = pacing::configure(
            &mut canvas,
            video.current_video_driver(),
            &mut fifo,
            unpaced,
        );
        cadence.sampling(
            std::env::var_os("DEMONICA_SAMPLING").as_deref(),
            o.replay.is_none() && o.interpolation && pacing::prefer_ramp(),
        );
        let mut playback = Playback::default();
        let audio = playback
            .open_audio(&sdl)
            .map_err(|e| log::warn!("Audio unavailable: {e}"))
            .ok();
        if let Some(stream) = &audio {
            stream.set_gain(mido::pacing::gain(o.volume, o.mute))?;
        }
        let mut d = Self {
            canvas,
            shared,
            events: sdl.event_pump()?,
            audio,
            playback,
            pad: None,
            pads: sdl.gamepad().ok(),
            deadline: None,
            cadence,
            fifo,
            unpaced,
            fast: FastForward::new(o.speed),
            focus: focus::Focus::default(),
            settings: false,
            dropped: None,
            rearm: restarting,
            center_stick: restarting,
            bindings: if o.console || o.replay.is_some() {
                Bindings::default()
            } else {
                Bindings::load(&crate::settings::read(&o.preferences_dir()?)?)
            },
            switch_art: false,
            switch_pack: false,
            style: o.layout,
            map_open: false,
            map_buttons: false,
            map_return: Default::default(),
            trigger: false,
            consume_back: false,
            consume_y: false,
            block_click: false,
            answer_tap: Default::default(),
            lesson_click: Default::default(),
            selection: Default::default(),
            file_click: Default::default(),
            row_click: Default::default(),
            reserve_click: Default::default(),
            partner_click: Default::default(),
            target_click: Default::default(),
            strip_click: Default::default(),
            command_click: Default::default(),
            legend_hold: None,
            map_tap: Default::default(),
            browse: Default::default(),
            peek: false,
            last: None,
            frames: 0,
            shared_frames: 0,
            effects: o.effects,
            _sdl: sdl,
        };
        d.connect();
        Ok(d)
    }
    fn connect(&mut self) {
        mido::input::reconnect(self.pads.as_ref(), &mut self.pad);
    }
    fn release_inputs(&mut self) {
        self.rearm = true;
        self.block_click = true;
        self.map_return = Default::default();
        self.answer_tap = Default::default();
        self.selection = Default::default();
        self.map_tap = Default::default();
        self.browse = Default::default();
        self.lesson_click = Default::default();
        self.file_click = Default::default();
        self.row_click = Default::default();
        self.reserve_click = Default::default();
        self.partner_click = Default::default();
        self.target_click = Default::default();
        self.strip_click = Default::default();
        self.command_click = Default::default();
        self.legend_hold = None;
        self.peek = false;
    }
    pub fn poll(&mut self, live: bool) -> Result<Option<InputState>> {
        let mut reconnect = false;
        let mut disconnected = false;
        let mut click = None;
        let mut lost_focus = false;
        let mut back = false;
        let mut toggle = false;
        let mut wheel = None;
        // Preserve a press and release that crossed the same presentation.
        let mut pressed = Vec::new();
        let mut buttons = Vec::new();
        let page = self.last.as_ref().map_or("", |p| p.page);
        for event in self.events.poll_iter() {
            // Use the last intentional input, not controller presence.
            // A stationary mouse or a drifting stick must not flip the HUD.
            match &event {
                Event::KeyDown { repeat: false, .. }
                | Event::MouseButtonDown { .. }
                | Event::MouseWheel { .. }
                | Event::FingerDown { .. }
                | Event::FingerMotion { .. } => self.map_buttons = true,
                Event::MouseMotion { xrel, yrel, .. } if *xrel != 0. || *yrel != 0. => {
                    self.map_buttons = true
                }
                Event::GamepadButtonDown { .. } => self.map_buttons = false,
                Event::GamepadAxisMotion { value, .. } if value.unsigned_abs() > 12000 => {
                    self.map_buttons = false
                }
                _ => {}
            }
            // The file manager can still own keyboard focus during a drop.
            if let Event::DropFile {
                window_id,
                filename,
                ..
            } = event
            {
                if live && window_id == self.canvas.window().id() {
                    self.dropped.get_or_insert_with(|| filename.into());
                }
                continue;
            }
            if !self.focus.accepts(self.canvas.window(), &event) {
                continue;
            }
            match event {
                Event::Window {
                    win_event: sdl3::event::WindowEvent::FocusLost,
                    ..
                } => lost_focus = true,
                Event::Quit { .. }
                | Event::KeyDown {
                    keycode: Some(Keycode::F10),
                    ..
                } => return Ok(None),
                Event::KeyDown {
                    keycode: Some(Keycode::F11),
                    repeat: false,
                    ..
                } => {
                    let w = self.canvas.window_mut();
                    w.set_fullscreen(w.fullscreen_state() == sdl3::video::FullscreenType::Off)?;
                }
                Event::KeyDown {
                    keycode: Some(Keycode::F6),
                    repeat: false,
                    ..
                } => self.settings = true,
                Event::KeyDown {
                    keycode: Some(Keycode::F8),
                    repeat: false,
                    ..
                }
                | Event::GamepadButtonDown {
                    button: Button::LeftStick,
                    ..
                } => self.switch_art = true,
                Event::KeyDown {
                    keycode: Some(Keycode::F7),
                    repeat: false,
                    ..
                }
                | Event::GamepadButtonDown {
                    button: Button::RightStick,
                    ..
                } => self.switch_pack = true,
                Event::KeyDown {
                    scancode: Some(key),
                    repeat: false,
                    ..
                } => pressed.push(key),
                Event::GamepadButtonDown { button, .. } => buttons.push(button),
                Event::GamepadAdded { .. } => reconnect = true,
                Event::GamepadRemoved { which, .. } => {
                    disconnected |= self
                        .pad
                        .as_ref()
                        .is_some_and(|p| !p.connected() || p.id().ok() == Some(which));
                    reconnect = true;
                }
                Event::MouseWheel {
                    integer_y,
                    mouse_x,
                    mouse_y,
                    ..
                } if integer_y != 0 => {
                    wheel = Some((mouse_x, mouse_y, integer_y));
                }
                Event::MouseButtonDown {
                    mouse_btn: sdl3::mouse::MouseButton::Left,
                    x,
                    y,
                    ..
                } => click = Some((x, y)),
                Event::MouseButtonDown {
                    mouse_btn: sdl3::mouse::MouseButton::Right,
                    ..
                } => back = true,
                _ => (),
            }
        }
        if reconnect {
            self.connect()
        }
        let ready = self.focus.ready(self.canvas.window());
        if lost_focus || !ready {
            self.release_inputs();
            self.switch_art = false;
            self.switch_pack = false;
            self.settings = false;
        }
        let keys = self.events.keyboard_state();
        let held = |key| keys.is_scancode_pressed(key) || pressed.contains(&key);
        let axis = |key| {
            self.pad
                .as_ref()
                .map_or(0., |p| p.axis(key) as f32 / 32768.)
        };
        let lt = axis(Axis::TriggerLeft) > 0.5;
        self.settings |=
            self.dropped.is_some() || (!self.rearm && lt && buttons.contains(&Button::Start));
        if self.fast.update(
            live && !self.settings
                && !disconnected
                && !self.rearm
                && !lost_focus
                && self.canvas.window().has_input_focus(),
            held(self.bindings.keys[bindings::FAST]),
            -axis(Axis::RightY),
        ) {
            // Keep queued audio through a rate change. Clearing it here
            // would drop the end of the last spoken line on every press.
            if self.fast.ratio() > 1. {
                self.deadline = None;
            }
            self.cadence.pending = 0;
            self.cadence.recovery = std::time::Duration::ZERO;
            self.playback.reset_clock();
            if let Some(stream) = &self.audio {
                pacing::set_frequency(
                    stream,
                    self.fast.audio_rate(stream, self.playback.target())?,
                )?;
            }
        }
        if self.rearm {
            self.center_stick = true;
            self.rearm = !ready
                || lt
                || axis(Axis::TriggerRight) > 0.5
                || self
                    .pad
                    .as_ref()
                    .is_some_and(|p| self.bindings.buttons.iter().any(|&b| p.button(b)))
                || self.bindings.keys[..bindings::FAST]
                    .iter()
                    .copied()
                    .any(held)
                || [
                    Key::Return,
                    Key::Escape,
                    Key::Up,
                    Key::Down,
                    Key::Left,
                    Key::Right,
                ]
                .into_iter()
                .any(held)
                || self.events.mouse_state().left();
            self.peek = false;
            return Ok(Some(InputState::default()));
        }
        if self.settings {
            self.release_inputs();
            return Ok(Some(InputState::default()));
        }
        self.peek = held(self.bindings.keys[bindings::PEEK]) || lt;
        let map_key = self.bindings.keys[bindings::MAP];
        toggle |= pressed.contains(&map_key);
        let trigger = axis(Axis::TriggerRight) > 0.5;
        toggle |= trigger && !self.trigger;
        self.trigger = trigger;
        let mut input = InputState::default();
        input.buttons = self.bindings.guest(held, |b| {
            buttons.contains(&b) || self.pad.as_ref().is_some_and(|p| p.button(b))
        });
        if matches!(page, "title" | "difficulty") {
            if input.buttons.contains(Pad::LEFT) {
                input.buttons.remove(Pad::LEFT);
                input.buttons.insert(Pad::UP);
            }
            if input.buttons.contains(Pad::RIGHT) {
                input.buttons.remove(Pad::RIGHT);
                input.buttons.insert(Pad::DOWN);
            }
        }
        let [forward, backward, left, right] = self.bindings.movement(held);
        // A held menu direction must not step into the dungeon. Only mute
        // the stick itself so a drifting pad cannot disable other controls.
        let (sx, sy) = (axis(Axis::LeftX), -axis(Axis::LeftY));
        self.center_stick &= sx.hypot(sy) > 0.18;
        let x = if left || right || self.center_stick {
            (right as i8 - left as i8) as f32
        } else {
            sx
        };
        let y = if forward || backward || self.center_stick {
            (forward as i8 - backward as i8) as f32
        } else {
            sy
        };
        let (x, y) = if page == "difficulty" && x.abs() > y.abs() {
            (0., -x)
        } else {
            (x, y)
        };
        let len = x.hypot(y);
        if len > 0.18 {
            input.circle_x = x / len.max(1.);
            input.circle_y = y / len.max(1.)
        }
        let mouse = self.events.mouse_state();
        let focused = self.canvas.window().has_input_focus() && !self.peek;
        let mut lesson_press = false;
        let mut file_press = None;
        let mut row_press = None;
        let mut reserve_press = None;
        let mut partner_press = None;
        let mut target_press = None;
        let mut strip_press = None;
        if !mouse.left() && click.is_none() {
            self.block_click = false;
        }
        if let (Some(plan), Some((x, y))) = (
            &self.last,
            click.or_else(|| mouse.left().then(|| (mouse.x(), mouse.y()))),
        ) {
            let (dx, dy, k) = viewport(self.canvas.window().size());
            let (x, y) = ((x - dx) / k, (y - dy) / k);
            if click.is_some() && !self.peek && plan.inset(x, y) {
                toggle = true;
                self.block_click = true;
            } else if !self.block_click {
                let touch = plan.touch(x, y);
                if page == "files" {
                    if click.is_some() && focused {
                        file_press = touch;
                    }
                    self.block_click = true;
                } else if plan.key_strip.is_some() && matches!(touch, Some((_, 218..))) {
                    if click.is_some() && focused {
                        strip_press = touch.and_then(crate::desktop_choice::StripClick::hit);
                    }
                    self.block_click = true;
                } else if plan.partners.is_some() {
                    if focused && !lost_focus && click.is_some() {
                        partner_press = touch;
                    }
                    self.block_click = true;
                } else if let Some(targets) = plan.targets {
                    if focused && !lost_focus && click.is_some() {
                        target_press = targets.hit(x, y, touch);
                    }
                    self.block_click = true;
                } else if plan.reserve_picker {
                    if click.is_some() && focused {
                        reserve_press = touch;
                    }
                    self.block_click = true;
                } else if plan.row_list.is_some()
                    || matches!(page, "documents" | "mission-log" | "condition")
                {
                    if click.is_some() && focused {
                        row_press = touch;
                    }
                    self.block_click = true;
                } else if page == "map-select" {
                    if click.is_some() && focused {
                        if let (Some(rows), Some((u, v))) = (plan.choices, touch) {
                            if u >= 258 && v < 16 {
                                input.touch = touch;
                            } else {
                                self.selection.destination(rows, u, v);
                            }
                        }
                    }
                    self.block_click = true;
                } else if matches!(page, "tutorial" | "disembark") {
                    if click.is_some() && focused {
                        if let ("disembark", Some(rows), Some((u, v @ 0..=187))) =
                            (page, plan.choices, touch)
                        {
                            self.selection.destination(rows, u, v);
                        } else if !self.selection.moving() || !matches!(touch, Some((266.., 220..)))
                        {
                            self.lesson_click.press(touch);
                            lesson_press = true;
                        }
                    }
                    self.block_click = true;
                } else if let (Some(rows), Some((_, v))) = (plan.choices, touch) {
                    if click.is_some() && !self.peek {
                        self.selection.click(rows, v);
                    }
                    self.block_click = true;
                } else if let Some(grid) = plan.commands {
                    if click.is_some() && focused && !lost_focus {
                        if let Some(cell) = touch.and_then(|(u, v)| grid.at(u, v)) {
                            self.command_click.click(grid, cell);
                        }
                    }
                    // Do not let a held press turn into a stylus drag in
                    // the skill or item list that opens under it.
                    self.block_click = true;
                } else {
                    input.touch = touch;
                }
            }
        }
        // Redux scrolls the current article with Y + Up/Down. Plain
        // directions change the selected document instead.
        let scrollable = focused
            && self.last.as_ref().is_some_and(|p| p.scroll_hint)
            && !self.row_click.moving()
            && input.circle_x == 0.
            && input.circle_y == 0.;
        if scrollable {
            let action = click
                .map(|(x, y)| (x, y, 0))
                .or(wheel.filter(|_| !mouse.left()));
            if let (Some(plan), Some((x, y, delta))) = (&self.last, action) {
                let (dx, dy, k) = viewport(self.canvas.window().size());
                let direction = plan.article_scroll((x - dx) / k, (y - dy) / k, delta);
                if direction != 0 {
                    self.lesson_click.scroll(direction);
                    lesson_press = true;
                }
            }
        }
        // Only these pages label B as Back. On a picker, the wheel over
        // the character sheet opens Profile or Skills. The roster owns its
        // own space. Check live availability in StripClick for both paths.
        if let Some(plan) = self
            .last
            .as_ref()
            .filter(|_| focused && click.is_none() && !mouse.left() && !self.row_click.moving())
        {
            if back
                && (plan.reserve_picker
                    || matches!(page, "target" | "battle" | "deck" | "mission-menu")
                        && !lost_focus
                        && plan.key_strip.is_some_and(|k| k[4])
                    || page == "dossier"
                        && plan.key_strip == Some([true, true, false, false, true, false])
                    || matches!(
                        page,
                        "apps" | "condition" | "mission-log" | "documents" | "list" | "fusion-list"
                    ))
            {
                strip_press = Some(Pad::B);
            } else if let Some((x, y, delta)) = wheel.filter(|_| plan.reserve_picker && !scrollable)
            {
                let (dx, dy, k) = viewport(self.canvas.window().size());
                let (x, y) = ((x - dx) / k, (y - dy) / k);
                if plan.on_sheet(x, y) {
                    strip_press = Some(if delta > 0 { Pad::L } else { Pad::R });
                }
            }
        }
        if self.row_click.moving() && strip_press == Some(Pad::A) {
            strip_press = None;
        }
        self.strip_click.poll(
            self.last
                .as_ref()
                .filter(|_| focused)
                .and_then(|p| p.key_strip),
            strip_press,
            &mut input.buttons,
        );
        self.partner_click.poll(
            self.last
                .as_ref()
                .filter(|_| focused && !lost_focus && input.circle_x == 0. && input.circle_y == 0.)
                .and_then(|p| p.partners),
            partner_press,
            &mut input.buttons,
        );
        self.target_click.poll(
            self.last
                .as_ref()
                .filter(|_| focused && !lost_focus && input.circle_x == 0. && input.circle_y == 0.)
                .and_then(|p| p.targets),
            target_press,
            &mut input.buttons,
        );
        self.reserve_click.poll(
            self.last
                .as_ref()
                .filter(|_| focused && input.circle_x == 0. && input.circle_y == 0.)
                .and_then(|p| p.reserve_grid),
            reserve_press,
            &mut input.buttons,
        );
        self.row_click.poll(
            self.last
                .as_ref()
                .filter(|_| focused && input.circle_x == 0. && input.circle_y == 0.)
                .and_then(|p| p.row_list),
            row_press,
            &mut input.buttons,
        );
        self.file_click.poll(
            self.last
                .as_ref()
                .filter(|_| focused && input.circle_x == 0. && input.circle_y == 0.)
                .and_then(|p| p.file_list),
            file_press,
            &mut input.buttons,
        );
        self.lesson_click.poll(
            focused
                && matches!(
                    page,
                    "tutorial" | "disembark" | "documents" | "mission-log" | "mission-menu"
                ),
            scrollable,
            focused && mouse.left(),
            lesson_press,
            &mut input.buttons,
        );
        self.answer_tap.poll(
            self.last
                .as_ref()
                .filter(|_| {
                    matches!(page, "choice" | "file-confirm" | "difficulty")
                        && focused
                        && click.is_none()
                })
                .and_then(|p| p.choices),
            self.bindings.confirm(&pressed, &buttons),
            &mut input.buttons,
        );
        self.selection.poll(
            self.last
                .as_ref()
                .filter(|_| {
                    !matches!(page, "disembark" | "map-select")
                        || (focused && input.circle_x == 0. && input.circle_y == 0.)
                })
                .and_then(|plan| plan.choices),
            &mut input.buttons,
        );
        self.command_click.poll(
            self.last
                .as_ref()
                .filter(|_| focused && !lost_focus && input.circle_x == 0. && input.circle_y == 0.)
                .and_then(|p| p.commands),
            &mut input.buttons,
        );
        let map_back_click = back && focused && !mouse.left() && click.is_none();
        let back = input.buttons.contains(Pad::B);
        let y = input.buttons.contains(Pad::Y);
        if !back {
            self.consume_back = false;
        }
        if !y {
            self.consume_y = false;
        }
        if !back && !y && !trigger && !held(map_key) {
            self.legend_hold = None;
        }
        let was_open = self.map_open;
        let held_legend = self.legend_hold.is_some();
        if matches!(page, "map" | "field" | "legend") && !self.peek {
            let dismiss = (back || map_back_click) && !self.consume_back && page != "field";
            let legend = y && !self.consume_y && page != "field";
            if dismiss {
                self.consume_back = true
            }
            if y && legend {
                self.consume_y = true
            }
            if page == "legend" && (toggle || dismiss || legend) {
                self.legend_hold.get_or_insert((100, 33));
            } else if page != "legend" && legend {
                self.legend_hold.get_or_insert((11, 190));
            } else if (toggle || dismiss) && page != "legend" {
                self.map_open = !self.map_open;
            }
            if !held_legend {
                input.touch = self.legend_hold.or(input.touch);
            }
        } else {
            self.legend_hold = None
        }
        if page == "map-select" {
            // Let B reach the game while FIELD is active, but do not
            // also close the expanded map when that same press returns.
            self.consume_back = back;
            if (map_back_click || toggle) && self.last.as_ref().is_some_and(|p| p.choices.is_some())
            {
                input.touch = Some((281, 8));
            }
        } else if self.consume_back {
            input.buttons.remove(Pad::B);
        }
        if self.consume_y {
            input.buttons.remove(Pad::Y);
        }
        let closing = was_open && !self.map_open;
        let floor = wheel
            .filter(|&(x, y, _)| {
                let (dx, dy, k) = viewport(self.canvas.window().size());
                self.last
                    .as_ref()
                    .is_some_and(|plan| plan.touch((x - dx) / k, (y - dy) / k).is_some())
            })
            .map_or(0, |(_, _, delta)| delta);
        let map_keypress = self.browse.poll(
            matches!(page, "map" | "legend") || (page == "field" && self.map_open),
            page == "map" && focused && !lost_focus && !closing && !mouse.left() && click.is_none(),
            floor,
            &mut input,
        );
        if page == "map" && !closing {
            self.map_return.track_map(input.touch);
        }
        let recenter = self.map_return.poll(
            closing,
            self.last.as_ref().is_some_and(|p| p.map_back),
            focused
                && !lost_focus
                && (closing || (!self.map_open && page == "field"))
                && click.is_none()
                && !mouse.left(),
            &mut input,
        );
        let map_active = focused
            && was_open == self.map_open
            && input.buttons.is_empty()
            && input.circle_x == 0.
            && input.circle_y == 0.
            && (click.is_some() || !mouse.left());
        if recenter {
            input.touch = Some((304, 117));
        }
        self.map_tap.poll(
            map_active.then_some(page),
            recenter
                || click.is_some()
                || map_keypress
                || map_back_click
                || (toggle && page == "map-select")
                || (!held_legend && self.legend_hold.is_some()),
            &mut input.touch,
        );
        Ok(Some(input))
    }
    pub fn minimap(&self, setting: crate::field::Minimap) -> crate::field::Minimap {
        if self.map_return.recentering() {
            crate::field::Minimap::Off
        } else {
            setting
        }
    }

    pub fn request_sample(&mut self, gpu: &mut zakuro_gpu::Gpu) {
        self.playback.started = Some(Instant::now());
        if self.shared.is_some() && gpu.interpolates() {
            self.cadence.request_sample(gpu, self.fast.ratio() > 1.);
        } else if self.cadence.pending != 0 {
            self.cadence.pending = 0;
            gpu.display_phase(None, Some(false));
        }
    }
    pub fn audio(&mut self, samples: &[[i16; 2]]) -> Result<()> {
        if let Some(stream) = &self.audio {
            let speed = self.fast.audio_rate(stream, self.playback.target())?;
            self.playback.push_audio(stream, samples, speed, 0, false)?;
        }
        Ok(())
    }
    pub fn draw<'a>(
        &mut self,
        s: &mut System,
        creator: &'a TextureCreator<WindowContext>,
        layers: &mut Layers<'a>,
        bottom: &Screen,
        mut plan: Layout,
        path: Option<&Path>,
    ) -> Result<()> {
        // Keep input hit regions paired with the last displayed picture.
        if !self.fast.present(path.is_some()) {
            return Ok(());
        }

        // Reuse the prior textures without a GPU readback. Only the
        // drawing rectangles survive the swap, with all hits disabled.
        let hold = plan.hold_menu();
        if hold {
            if let Some(previous) = &mut self.last {
                std::mem::swap(&mut plan.parts, &mut previous.parts);
                std::mem::swap(&mut plan.rims, &mut previous.rims);
                for part in &mut plan.parts {
                    part.active = false;
                }
            }
        }
        self.paint(s, creator, layers, bottom, &plan, hold, path)?;
        // The extra top sample has no new HID or guest tick. Keep the
        // lower LCD, host motion and hit regions of the same presentation.
        if !hold
            && layers.native
            && self.cadence.pending != 0
            && self.fast.ratio() == 1.
            && s.gpu.next_sample()
        {
            if let Some(deadline) = &mut self.deadline {
                *deadline += self.cadence.consume();
            }
            self.paint(s, creator, layers, bottom, &plan, false, None)?;
        }
        self.last = Some(plan);
        if !self.unpaced {
            let fast = self.fast.ratio() > 1.;
            let step = if fast {
                pacing::STEP
            } else {
                self.cadence.advance()
                    + self
                        .cadence
                        .recover(pacing::prebuffer_surplus(self.playback.reserve))
            };
            if let Some(deadline) = &mut self.deadline {
                *deadline += step;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn paint<'a>(
        &mut self,
        s: &mut System,
        creator: &'a TextureCreator<WindowContext>,
        layers: &mut Layers<'a>,
        bottom: &Screen,
        plan: &Layout,
        hold: bool,
        path: Option<&Path>,
    ) -> Result<()> {
        let top_size = (400 * s.gpu.scale(), 240 * s.gpu.scale());
        let mut native = hold && layers.native;
        if !hold && self.shared.is_some() {
            let target = presenter::target(
                &mut self.canvas,
                &self.shared,
                creator,
                &mut layers.composed,
                top_size,
            )?;
            let params = zakuro_gpu::DisplayParams {
                target,
                size: [top_size.0, top_size.1],
                canvas: [0; 2],
                pixels: &[],
                revision: 0,
                damage: None,
                offset: [0.; 2],
                gap: 0.,
                column_gap: [0.; 2],
                opacity: 1.,
                style: self.effects.style,
                mask: self.effects.mask,
                gain: self.effects.gain as f32 / 10.,
                sharpness: self.effects.sharpness as f32 / 100.,
            };
            if let Some(bytes) = s.display_top(&params)? {
                if !bytes.is_empty() {
                    let frame = layers.composed.as_mut().unwrap();
                    frame.finish();
                    frame.texture.update(None, bytes, top_size.0 as usize * 4)?;
                } else {
                    self.shared_frames += 1
                }
                native = true;
            }
        }
        layers.native = native;
        if !hold && !native {
            let src = zakuro_common::Screen::Top;
            let top = s
                .upright_screen(src, s.shows_between())
                .unwrap_or_else(|| s.read_screen_scaled(src));
            upload(creator, &mut layers.top, &top)?;
        }
        if !hold && plan.parts.iter().any(|p| p.lower) {
            upload(creator, &mut layers.bottom, plan.surface(bottom))?;
        }
        if let Some(orders) = plan.orders.as_ref() {
            upload(creator, &mut layers.orders, orders)?;
        }
        let (x, y, k) = viewport(self.canvas.output_size()?);
        self.canvas.set_draw_color(Color::RGB(0, 0, 0));
        self.canvas.clear();
        for (i, screen) in plan.rims.iter().enumerate() {
            if i == layers.rims.len() {
                layers.rims.push((Arc::default(), None));
            }
            let (last, texture) = &mut layers.rims[i];
            if !Arc::ptr_eq(last, &screen.0) {
                upload(creator, texture, screen)?;
                *last = screen.0.clone();
            }
        }
        for part in &plan.parts {
            let t = if let Some(i) = part.rim {
                layers.rims[i].1.as_mut().unwrap()
            } else if part.order {
                layers.orders.as_mut().unwrap()
            } else if part.lower {
                layers.bottom.as_mut().unwrap()
            } else if native {
                &mut layers.composed.as_mut().unwrap().texture
            } else {
                layers.top.as_mut().unwrap()
            };
            t.set_scale_mode(sdl3::render::ScaleMode::Linear);
            t.set_alpha_mod(part.alpha);
            t.set_blend_mode(if part.alpha < 255 || plan.translucent(part) {
                sdl3::render::BlendMode::Blend
            } else {
                sdl3::render::BlendMode::None
            });
            let sc = if part.rim.is_some() {
                1.
            } else if part.order {
                t.query().width as f32 / 320.
            } else {
                t.query().height as f32 / 240.
            };
            let [sx, sy, sw, sh] = part.source.map(|v| v * sc);
            let [dx, dy, dw, dh] = part.dest.map(|v| v * k);
            self.canvas.copy(
                t,
                FRect::new(sx, sy, sw, sh),
                FRect::new(x + dx, y + dy, dw, dh),
            )?;
        }
        if let Some(path) = path {
            let image = self
                .canvas
                .read_pixels(None)?
                .convert_format(PixelFormat::RGBA32)?;
            let (w, h) = (image.width(), image.height());
            let pitch = image.pitch() as usize;
            let rgba = image.with_lock(|b| {
                b.chunks_exact(pitch)
                    .flat_map(|row| row[..w as usize * 4].iter().copied())
                    .collect()
            });
            crate::save(path, &(Arc::new(rgba), w, h))?;
        }
        let now = Instant::now();
        let mut target = self.deadline.unwrap_or(now);
        if !self.unpaced && now < target {
            std::thread::sleep(target - now)
        }
        let submit = Instant::now();
        self.canvas.present();
        let fast = self.fast.ratio() > 1.;
        let spare = pacing::prebuffer_surplus(self.playback.reserve);
        #[cfg(target_os = "linux")]
        if !fast {
            self.cadence
                .align_submit(&self.canvas, &mut target, self.frames < 24, spare);
        }
        let done = Instant::now();
        self.playback.record_present(now, submit, done);
        if let Some(started) = self.playback.started.take().filter(|_| !fast) {
            if self.fifo {
                target = self
                    .cadence
                    .fifo_deadline(&self.playback, target, started, submit, done);
            }
            let work = now.saturating_duration_since(started);
            if self.cadence.period.is_some() {
                self.cadence.budget.observe(work);
            }
            self.playback.observe(work + done.duration_since(submit));
            self.playback.prepare(work);
        }
        if done.saturating_duration_since(target) > pacing::STEP * 4 {
            target = done;
            self.cadence.recovery = std::time::Duration::ZERO;
        }
        self.deadline = Some(target);
        self.frames += 1;
        Ok(())
    }
    pub fn measure(
        &self,
        trace: &mut mido::metrics::Trace,
        frame: u64,
        start: Instant,
        guest_end: Instant,
        between: bool,
        dump: bool,
    ) -> Result<()> {
        use mido::metrics::{Scene, Tick};
        let scene = match self.last.as_ref().map(|l| l.page).unwrap_or_default() {
            "field" | "scan" | "map" | "legend" | "map-select" => Scene::Field,
            "action" | "battle" | "target" | "negotiation" | "analysis" | "condition"
            | "outcome" => Scene::Combat,
            "fusion" | "fusion-list" => Scene::Fusion,
            "message" | "choice" | "field-choice" | "field-message" => Scene::Dialogue,
            "files" | "file-confirm" | "splash" | "difficulty" | "name" => Scene::Boot,
            "scene" | "panorama" | "pair" | "touch" | "" => Scene::Other,
            _ => Scene::Menu,
        };
        trace.record(
            Tick {
                frame,
                scene,
                between,
                dump,
                start,
                guest_end,
            },
            &self.playback,
            self.frames,
        )?;
        Ok(())
    }
    pub fn summary(&self) {
        println!(
            "presented={} shared_frames={} starved={} dropped_samples={}",
            self.frames, self.shared_frames, self.playback.starved, self.playback.discarded
        )
    }
}
fn upload<'a>(
    creator: &'a TextureCreator<WindowContext>,
    layer: &mut Option<Texture<'a>>,
    (rgba, w, h): &Screen,
) -> Result<()> {
    if layer.as_ref().is_none_or(|t| {
        let q = t.query();
        (q.width, q.height) != (*w, *h)
    }) {
        *layer = Some(creator.create_texture_streaming(PixelFormat::RGBA32, *w, *h)?);
    }
    layer
        .as_mut()
        .unwrap()
        .update(None, rgba, *w as usize * 4)?;
    Ok(())
}
