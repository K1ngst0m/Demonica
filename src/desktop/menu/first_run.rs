//! Controller-friendly first launch and recovery when a system dialog fails.
use super::*;
use crate::setup::{Choice, GamePrompt};
use draw::{Paint, H, W};

const REJECTED: &str = "Cannot open this file. Choose another US copy.";

pub(crate) fn pick_game<T>(
    o: &Options,
    prompt: GamePrompt,
    verify: impl Fn(&Path) -> Result<T>,
) -> Result<Choice<T>> {
    let ds = matches!(prompt, GamePrompt::Ds | GamePrompt::LauncherDs);
    let mut browser = if matches!(prompt, GamePrompt::LauncherDs) {
        None
    } else {
        Some(
            Browser::open(&o.preferences_dir()?, false)?.with_extensions(if ds {
                &["nds"]
            } else {
                &["3ds", "cci", "cia"]
            }),
        )
    };
    let lang = language::Language::new(&o.menu_language);
    let (title, format, help) = if browser.is_none() {
        (
            "DS GAME REQUIRED",
            "RecompLauncher",
            "Choose your original US .nds in RecompLauncher Setup.",
        )
    } else if ds {
        (
            "SELECT DS GAME",
            "BMTE  /  .nds",
            "Choose the original US DS game. A opens a file or folder. B goes back.",
        )
    } else {
        (
            "SELECT REDUX GAME",
            "AJ9E  /  .3ds  .cci  .cia",
            "Choose your decrypted US copy. A opens a file or folder. B goes back.",
        )
    };
    let sdl = sdl3::init()?;
    let video = sdl.video()?;
    let mut window = video.window("Demonica", W as u32, H as u32);
    window.position_centered().resizable();
    if o.fullscreen || (!o.windowed && mido::pacing::steam_deck()) {
        window.fullscreen();
    }
    let window = window.build()?;
    // No ROM or renderer settings are needed to display the picker.
    let mut canvas = sdl3::render::create_renderer(window, None)?;
    let creator = canvas.texture_creator();
    let mut texture = creator.create_texture_streaming(PixelFormat::RGBA32, W as u32, H as u32)?;
    texture.set_scale_mode(sdl3::render::ScaleMode::Linear);
    let mut paint = Paint::new(None)?;
    let mut events = sdl.event_pump()?;
    let pads = sdl.gamepad().ok();
    let connect = || {
        pads.as_ref().and_then(|s| {
            s.gamepads()
                .ok()?
                .into_iter()
                .find_map(|id| s.open(id).ok())
        })
    };
    let mut pad = connect();
    let mut stick = Stick::new(pad.as_ref());
    let mut focus = focus::Focus::default();
    let mut selected = 0;
    let mut note = lang.text(match prompt {
        GamePrompt::RetryRedux => REJECTED,
        _ => help,
    });
    let classic = o.campaign == Campaign::ClassicPreview;
    loop {
        let (mut rows, fallback) = if let Some(browser) = &browser {
            let rows: Vec<_> = browser
                .rows()
                .into_iter()
                .map(|(name, v)| Line::Setting(lang.path(&name), v, false))
                .collect();
            // Only offer switching at the list of locations, just above Back.
            let fallback =
                (ds && browser.hint() == mido::i18n::MOD_BROWSE_HINT).then_some(rows.len() - 1);
            (rows, fallback)
        } else {
            // Confirming the default exits without modifying the profile.
            (
                vec![Line::Setting(
                    lang.text("Return to Launcher"),
                    String::new(),
                    false,
                )],
                Some(1),
            )
        };
        if let Some(row) = fallback {
            let label = if classic {
                "Switch to Redux"
            } else {
                "Use Redux artwork"
            };
            rows.insert(row, Line::Setting(lang.text(label), String::new(), false));
        }
        let hint = if fallback == Some(selected) {
            lang.text(if classic {
                "Use Redux saves and artwork. Your Classic saves will stay separate."
            } else {
                "Keep your current saves and use Redux artwork without the DS file."
            })
        } else {
            note.clone()
        };
        texture.update(
            None,
            paint.draw(&lang, title, format, &rows, selected, &hint),
            W * 4,
        )?;
        let (x, y, k) = viewport(canvas.output_size()?);
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        canvas.copy(&texture, None, FRect::new(x, y, k * 400., k * 240.))?;
        canvas.present();
        let action = loop {
            let ev = if focus.waiting_for_keys(canvas.window()) {
                let Some(ev) = events.wait_event_timeout(std::time::Duration::from_millis(12))
                else {
                    continue;
                };
                ev
            } else {
                events.wait_event()
            };
            if !focus.accepts(canvas.window(), &ev) {
                continue;
            }
            if matches!(
                ev,
                Event::GamepadAdded { .. } | Event::GamepadRemoved { .. }
            ) && !pad.as_ref().is_some_and(Gamepad::connected)
            {
                pad = connect();
            }
            if let Some(action) = navigation(ev, &mut stick, pad.as_ref()) {
                break action;
            }
        };
        let action = if let Action::Point(x, y) = action {
            let Some((row, _)) = point_row(canvas.window().size(), x, y, rows.len()) else {
                continue;
            };
            selected = row;
            Action::Edit(0)
        } else {
            action
        };
        let picked = match action {
            Action::Move(d) => {
                selected = (selected as i32 + d).rem_euclid(rows.len() as i32) as usize;
                note = lang.text(help);
                continue;
            }
            Action::Quit | Action::Close => return Ok(Choice::Cancel),
            Action::Edit(0) if fallback == Some(selected) => return Ok(Choice::UseRedux),
            Action::Edit(0) | Action::Back => {
                let Some(browser) = &mut browser else {
                    return Ok(Choice::Cancel);
                };
                if matches!(action, Action::Back) || selected + 1 == rows.len() {
                    browser.back()
                } else {
                    browser.select(selected)
                }
            }
            _ => continue,
        };
        match picked {
            Ok(Pick::Stay(row)) => {
                selected = row;
                note = lang.text(help);
            }
            Ok(Pick::Exit) => return Ok(Choice::Cancel),
            Ok(Pick::Open(path)) => {
                let path = std::path::absolute(path)?;
                match verify(&path) {
                    Ok(verified) => return Ok(Choice::File(path, verified)),
                    Err(e) => {
                        log::warn!("Rejected game image: {e}");
                        note = lang.text(REJECTED);
                    }
                }
            }
            Err(e) => note = e.to_string(),
        }
    }
}
