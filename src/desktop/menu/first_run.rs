//! The system portal can require a desktop mouse. Use the same controller
//! browser as System Config when the Deck has no usable saved game path.
use super::*;
use draw::{Paint, H, W};

pub(crate) fn pick_game<T>(
    o: &Options,
    ds: bool,
    verify: impl Fn(&Path) -> Result<T>,
) -> Result<Option<(PathBuf, T)>> {
    let mut browser = Browser::open(&o.preferences_dir()?, false)?.with_extensions(if ds {
        &["nds"]
    } else {
        &["3ds", "cci", "cia"]
    });
    let lang = language::Language::new(&o.menu_language);
    let (title, format, help) = if ds {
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
    let window = video
        .window("Demonica", W as u32, H as u32)
        .fullscreen()
        .build()?;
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
    let mut selected = 0;
    let mut note = lang.text(help);
    loop {
        let rows: Vec<_> = browser
            .rows()
            .iter()
            .map(|(name, v)| Line::Setting(lang.path(name), v.clone(), false))
            .collect();
        texture.update(
            None,
            paint.draw(&lang, title, format, &rows, selected, &note),
            W * 4,
        )?;
        let (x, y, k) = viewport(canvas.output_size()?);
        canvas.set_draw_color(Color::RGB(0, 0, 0));
        canvas.clear();
        canvas.copy(&texture, None, FRect::new(x, y, k * 400., k * 240.))?;
        canvas.present();
        let action = loop {
            let ev = events.wait_event();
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
        let picked = match action {
            Action::Move(d) => {
                selected = (selected as i32 + d).rem_euclid(rows.len() as i32) as usize;
                note = lang.text(help);
                continue;
            }
            Action::Quit | Action::Close => return Ok(None),
            Action::Point(x, y) => {
                let Some((row, _)) = point_row(canvas.window().size(), x, y, rows.len()) else {
                    continue;
                };
                selected = row;
                browser.select(row)
            }
            Action::Edit(0) => browser.select(selected),
            Action::Back => browser.back(),
            _ => continue,
        };
        match picked {
            Ok(Pick::Stay(row)) => {
                selected = row;
                note = lang.text(help);
            }
            Ok(Pick::Exit) => return Ok(None),
            Ok(Pick::Open(path)) => {
                let path = std::path::absolute(path)?;
                match verify(&path) {
                    Ok(verified) => return Ok(Some((path, verified))),
                    Err(e) => {
                        log::warn!("Rejected game image: {e}");
                        note = lang.text("Cannot open this file. Choose another US copy.");
                    }
                }
            }
            Err(e) => note = e.to_string(),
        }
    }
}
