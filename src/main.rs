mod backups;
mod boost;
mod campaign;
mod capture;
mod compression;
mod ds;
mod field;
mod hd_font;
mod redux;
mod retro;
#[cfg(test)]
mod review;
use mido::{saves, scene::Scene, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufWriter, Write},
    path::Path,
};
use zakuro_common::Screen;
use zakuro_core::{replay::Replay, Config, FrameOutcome};

fn save(path: &Path, (rgba, width, height): &zakuro_core::Screen) -> Result<()> {
    let mut out = png::Encoder::new(BufWriter::new(fs::File::create(path)?), *width, *height);
    out.set_color(png::ColorType::Rgba);
    out.set_depth(png::BitDepth::Eight);
    out.set_compression(png::Compression::Fast);
    let mut writer = out.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(())
}
mod desktop;
mod desktop_choice;
#[path = "../engine/adapters/display.rs"]
mod display;
mod options;
mod packages;
mod packs;
use mido::i18n;
mod settings;
mod setup;
mod view;
use desktop::Desktop;
use mido::presenter;
use options::Options;
use view::Layout;
use zakuro_core::{memory::config::host_clock, replay::Recorder};

enum End {
    Quit,
    Restart,
    Restore(saves::Prepared),
    Import(tempfile::TempDir),
}

fn run() -> Result<()> {
    let args: Vec<_> = ::mido::support::diagnostics::arguments().collect();
    // A settings restart can change campaigns. Drop the old session and its
    // library lock before resolving the new profile, just like a fresh launch.
    let mut restarting = false;
    loop {
        let Some(mut o) = Options::parse(args.iter().cloned())? else {
            return Ok(());
        };
        settings::apply(&mut o, &args)?;
        if o.ra == retro::Mode::Logout {
            return retro::logout(&o.data()?);
        }
        if let Some(command) = &o.saves {
            return command.run(&o.data()?, o.campaign);
        }
        if ::mido::support::diagnostics::enabled() {
            ::mido::support::stage(o.campaign.id());
        }
        let Some(game) = setup::game(&mut o)? else {
            return Ok(());
        };
        if o.verify || o.prepare {
            return Ok(());
        }
        let data = o.data()?;
        if o.headless && o.replay.is_some() {
            if let Some(scene) = std::env::var_os("DEMONICA_SCENE_LOAD") {
                o.campaign.check_scene(Path::new(&scene))?;
            }
        }
        let _guard = o.campaign.session(&data)?;
        let _library = packs::lock(&o, &data)?;
        // Keep the profile lock through the restart. Drop every guest archive and
        // the desktop before Mido publishes the replacement user tree.
        loop {
            match play(&o, &game, &data, restarting)? {
                End::Quit => return Ok(()),
                End::Restart => {
                    restarting = true;
                    break;
                }
                End::Import(stage) => {
                    saves::publish(&data, &stage.path().join("user"))?;
                    restarting = true;
                }
                End::Restore(restore) => {
                    restore.commit(&data)?;
                    restarting = true;
                }
            }
        }
    }
}

fn play(o: &Options, game: &setup::Game, data: &Path, restarting: bool) -> Result<End> {
    println!("campaign={}", o.campaign.id());
    if (o.replay.is_none() || o.take_over.is_some()) && !o.headless {
        if let Some(id) = backups::backup(data)? {
            println!("backup={id}");
        }
    }
    let donor = match o.campaign {
        campaign::Campaign::Redux => None,
        campaign::Campaign::ClassicPreview => {
            println!("Classic preview uses selected DS rules. See CLASSIC.md for coverage.");
            Some(ds::rules::mount(
                game.ds.as_ref().ok_or("Missing --ds")?,
                &game.path,
                data,
            )?)
        }
    };
    let packages = o
        .use_packages()
        .then(|| {
            let p = packages::Options::new(o, &game.path, data, donor.clone())?;
            packages::Active::load(p, !o.with_mods && o.record.is_none())
        })
        .transpose()?;
    if let Some(p) = &packages {
        p.selection.diagnose();
    }
    let clean = o.safe_mode.then(tempfile::tempdir).transpose()?;
    let mut art = ds::art::Artwork::open(o, game, data)?;
    let mut ra = retro::Session::start(
        o,
        &game.path,
        data,
        restarting,
        packages.as_ref().is_some_and(|p| p.donor.is_some()),
    )?;
    presenter::run_with_software(|renderer, startup| {
        let mut desktop = (!o.headless)
            .then(|| Desktop::open(o, renderer, restarting || game.picked))
            .transpose()?;
        // Apply and restart reuses the command line. Only a fresh Play or
        // a failed package load should put the player back in the manager.
        let open_mods = packages
            .as_ref()
            .is_some_and(|p| (o.manage_mods && !restarting) || p.selection.failure().is_some());
        let device = if o.headless && o.interpolation {
            Some(std::sync::Arc::new(zakuro_gpu::SharedDevice::new()?))
        } else {
            desktop.as_ref().and_then(|d| d.shared.clone())
        };
        startup.opened(device.is_some());
        if o.record.is_some() || o.headless {
            // A retry would reopen the recording and repeat its first inputs.
            startup.interactive();
        }
        ::mido::support::stage("load game and content");
        let mut replay = o.replay.as_deref().map(Replay::open).transpose()?;
        let clock = replay.as_ref().map_or_else(host_clock, Replay::clock);
        let mut s = redux::boot(
            &game.path,
            &game.code,
            o.campaign,
            o.boost,
            Config {
                data_dir: Some(data.to_path_buf()),
                clock: Some(clock),
                device,
                hardware_renderer: renderer != presenter::Renderer::Software,
                resolution: o.resolution,
                texture_packs: false,
                donor: packages.as_ref().map_or(&donor, |p| &p.donor).clone(),
                mod_data_dir: Some(clean.as_ref().map_or(data, |t| t.path()).to_path_buf()),
                ..Default::default()
            },
        )?;
        use ::mido::support::diagnostics as diag;
        diag::display(
            &s.gpu,
            o.resolution,
            o.fullscreen,
            o.safe_mode,
            o.volume,
            o.mute,
        );
        diag::language("ui", &o.menu_language);
        diag::facts(&[
            ("filter", o.effects.style as u64),
            ("filter_layers", o.effects.mask as u64),
            ("hd_font", o.hd_font as u64),
            ("ds_art", (o.art == ds::art::Art::Ds) as u64),
            ("ds_present", game.ds.is_some() as u64),
            ("exp", o.boost.exp as u64),
            ("macca", o.boost.macca as u64),
        ]);
        if let Some(d) = desktop.as_mut() {
            d.playback.renderer(s.gpu.draws_on_gpu());
        }
        if let Some(donor) = &donor {
            ds::rules::verify_mount(&s, donor)?;
        }
        let scene = Scene::begin(
            o.headless && replay.is_some(),
            |k| std::env::var_os(format!("DEMONICA_{k}")),
            &mut s,
        )?;
        if scene.start != 0 && o.campaign == campaign::Campaign::ClassicPreview {
            ds::capacity::verify_scene(&s.memory)?;
        }
        if scene.start >= o.frames {
            return Err("Scene starts after the requested range".into());
        }
        if o.video.is_some() && o.video_start > 0 && scene.start >= o.video_start {
            return Err("Video starts before the first available frame".into());
        }
        art.apply(&mut s.gpu)?;
        let direct = s.gpu.shows_directly();
        if direct && desktop.is_some() && !o.console {
            s.gpu.compose_top_transfers();
            s.gpu.prewarm_fragments(
                include_str!("../profiles/usa.fragments"),
                o.effects.mask != 0,
            );
            if o.anisotropy {
                s.gpu.enable_anisotropy();
            }
            o.effects
                .install(&mut s, include_str!("../profiles/usa.layers"));
        }
        if o.interpolation && !direct {
            if o.headless {
                return Err("Frame interpolation requires shared Vulkan.".into());
            }
            log::warn!("Frame interpolation unavailable on this display backend");
        }
        let mut menu = desktop
            .as_ref()
            .map(|_| {
                desktop::menu::Menu::new(o, game.ds.is_some(), packages.as_ref(), open_mods, direct)
            })
            .transpose()?;
        let mut interpolated = 0_u64;
        let mut recorder = o
            .record
            .as_deref()
            .map(|path| Recorder::create_new(path, clock))
            .transpose()?;
        let cap = data.join("captures");
        if !o.dump.is_empty() {
            fs::create_dir_all(&cap)?
        }
        let mut trace = if o.trace {
            let mut f = BufWriter::new(fs::File::create(data.join("trace.tsv"))?);
            writeln!(f, "frame\tpc\tdirect\tinterpreted\tbuttons\tpcm")?;
            Some(f)
        } else {
            None
        };
        let creator = desktop.as_ref().map(|d| d.canvas.texture_creator());
        let mut layers = desktop::Layers::default();
        let mut pcm = Sha256::new();
        let mut audio = 0;
        let mut completed = scene.start;
        let mut video_page = "";
        let mut pages = view::PageFlow::default();
        let mut previous_picture = None;
        field::ink::Ink::clear_pages();
        let mut field = field::Field::default();
        let mut lower = field::motion::Lower::default();
        let mut motion = view::motion::Motion::default();
        let mut video = o
            .video
            .as_deref()
            .map(|path| capture::Capture::open(path, o.size))
            .transpose()?;
        let hash_audio = o.trace || o.headless;
        let mut metrics = mido::metrics::Trace::open(
            data,
            desktop.is_some() && o.replay.is_some() && o.take_over.is_none(),
        )?;
        for frame in scene.start + 1..=o.frames {
            startup.frame(frame);
            let start = metrics.as_ref().map(|_| std::time::Instant::now());
            let priming = o.take_over.is_some_and(|first| frame < first);
            if Some(frame) == o.take_over {
                replay = None;
                println!("live_input={frame}");
            }
            let live = if let Some(d) = desktop.as_mut() {
                // Startup is independent of keyboard focus. The first poll can
                // clear pending shortcuts while SDL is still showing the window.
                if frame == 1 && open_mods {
                    startup.interactive();
                    if !d.pause(menu.as_mut().unwrap(), o, &mut s, &mut art)? {
                        break;
                    }
                }
                let Some(input) = d.poll(replay.is_none() && !o.console)? else {
                    break;
                };
                if std::mem::take(&mut d.settings) && replay.is_none() && !o.console {
                    startup.interactive();
                    if !d.pause(menu.as_mut().unwrap(), o, &mut s, &mut art)? {
                        break;
                    }
                }
                art.switch(
                    &mut s.gpu,
                    std::mem::take(&mut d.switch_art),
                    std::mem::take(&mut d.switch_pack),
                )?;
                if !input.buttons.is_empty() || input.touch.is_some() {
                    startup.interactive()
                }
                input
            } else {
                Default::default()
            };
            let input = replay.as_mut().map(|r| r.input(frame - 1)).unwrap_or(live);
            if let Some(rec) = recorder.as_mut() {
                rec.record(input)
            }
            s.set_input(input);
            let style = desktop.as_ref().map_or(o.layout, |d| d.style);
            if !o.console {
                let viewport = if menu.as_ref().map_or(o.fit_dungeon, |m| m.fit_dungeon) {
                    let size = desktop
                        .as_ref()
                        .map_or(o.size, |d| d.canvas.window().size());
                    field::Viewport::fit(size)
                } else {
                    field::Viewport::default()
                };
                field.map_buttons = desktop.as_ref().is_some_and(|d| d.map_buttons);
                field.begin(
                    &mut s.gpu,
                    style,
                    art.hd_labels(),
                    art.font_enabled(),
                    art.native_titles(),
                    viewport,
                )
            }
            if let Some(d) = desktop.as_mut().filter(|_| !priming) {
                d.request_sample(&mut s.gpu);
            }
            let outcome = s.run_frame();
            if let Some(client) = &mut ra {
                client.frame(&s.memory.phys.fcram);
            }
            let times = start.map(|t| (t, std::time::Instant::now()));
            if !o.console {
                field.finish(s.gpu.framebuffers[0].address_left());
                field.ink.identify(&s.memory.phys.fcram);
                let enabled = menu
                    .as_ref()
                    .map_or(o.interpolation, |m| m.interpolation.unwrap_or(false));
                let smooth = enabled && direct;
                if smooth != s.gpu.interpolates() {
                    s.set_interpolation(smooth);
                }
            }
            if outcome != FrameOutcome::Completed {
                return Err(format!("{outcome:?} at {frame}").into());
            }
            lower.advance(&s.gpu, frame);
            completed = frame;
            interpolated += u64::from(s.shows_between());
            let samples = s.take_audio();
            audio += samples.len();
            if hash_audio {
                for sample in samples.as_flattened() {
                    pcm.update(sample.to_le_bytes());
                }
            }
            if let Some(f) = &mut trace {
                writeln!(
                    f,
                    "{frame}\t{:08x}\t{}\t{}\t{:x}\t{audio}",
                    s.cpu.current_pc(),
                    s.recompiled_instructions,
                    s.interpreted_instructions,
                    input.buttons.bits()
                )?;
            }
            let dump = o.dump.contains(&frame);
            let filming = video.is_some() && frame >= o.video_start;
            // A replay can open directly on a confirmation. The mission
            // sheet behind FIELD SAVE stays visible while the white prompt
            // covers the selected file. Track its header through the lead-in
            // just like battle orders, even between sparse screenshots.
            let history = !o.console
                && ((field.visible.search && !field.visible.party) || field.visible.mission)
                && (video.is_some() || priming || !o.dump.is_empty());
            if dump || filming || history || (desktop.is_some() && !priming) {
                let read = |s: &mut zakuro_core::System, screen| {
                    s.upright_screen(screen, screen == Screen::Top && s.shows_between())
                        .or_else(|| s.upright_screen(screen, false))
                        .unwrap_or_else(|| s.read_screen_scaled(screen))
                };
                let bottom = lower.original(&mut s);
                field.visible.minimap = match (&desktop, &menu) {
                    (Some(d), Some(m)) => d.minimap(m.minimap),
                    _ => o.minimap,
                };
                let mut plan = Layout::new(
                    &bottom,
                    o.console,
                    desktop.as_ref().is_some_and(|d| d.peek),
                    field.visible,
                    desktop.as_ref().is_some_and(|d| d.map_open),
                );
                if field.visible.search && !o.console {
                    field.ink.remember(&mut plan);
                }
                pages.advance(&mut plan, &bottom, frame, field.visible);
                let sample =
                    s.gpu.interpolates() && motion.advance(&mut plan, frame, s.shows_between());
                plan.impacts(
                    field.hits.sample(lower.between),
                    &s.memory.phys.fcram,
                    art.native_titles(),
                );
                let bottom = if lower.between && sample {
                    s.upright_screen(Screen::Bottom, true).unwrap_or(bottom)
                } else {
                    bottom
                };
                if field.ink.has_text() || !plan.order_text.empty() {
                    let vp = if let Some(d) = &desktop {
                        desktop::viewport(d.canvas.output_size()?)
                    } else {
                        (
                            (o.size.0 as f32 - 1200.) * 0.5,
                            (o.size.1 as f32 - 720.) * 0.5,
                            3.,
                        )
                    };
                    field
                        .ink
                        .compose(&mut plan, vp, [s.shows_between(), lower.between && sample]);
                }
                if filming && o.trace && plan.page != video_page {
                    println!("display={frame} page={}", plan.page);
                    video_page = plan.page;
                }
                if dump {
                    println!("capture={frame} page={} hud={:?}", plan.page, field.visible)
                }
                if (dump || filming) && (desktop.is_none() || o.console) {
                    let top = read(&mut s, Screen::Top);
                    if dump && (o.console || o.dump_lcd) {
                        save(&cap.join(format!("top-{frame}.png")), &top)?;
                        save(&cap.join(format!("bottom-{frame}.png")), &bottom)?;
                    }
                    if filming || !o.console {
                        if !plan.hold_menu() {
                            previous_picture = None;
                        }
                        let picture = previous_picture
                            .get_or_insert_with(|| plan.snapshot(&top, &bottom, o.size));
                        if dump && !o.console {
                            save(&cap.join(format!("screen-{frame}.png")), &picture)?;
                        }
                        if filming {
                            video.as_mut().unwrap().frame(&picture.0, &samples)?;
                        }
                    }
                }
                if let Some(d) = desktop.as_mut().filter(|_| !priming) {
                    let path =
                        (dump && !o.console).then(|| cap.join(format!("screen-{frame}.png")));
                    if let Some((start, _)) = times {
                        d.playback.started = Some(start);
                    }
                    d.audio(&samples)?;
                    d.draw(
                        &mut s,
                        creator.as_ref().unwrap(),
                        &mut layers,
                        &bottom,
                        plan,
                        path.as_deref(),
                    )?;
                    if let (Some(trace), Some((start, guest_end))) = (metrics.as_mut(), times) {
                        d.measure(trace, frame, start, guest_end, s.shows_between(), dump)?;
                    }
                }
            }
            if desktop.is_some() || o.replay_pack {
                s.gpu.stage_replacements();
            }
            scene.finish_frame(data, &mut s, frame)?;
        }
        if let Some(trace) = metrics {
            trace.finish()?;
        }
        if let Some(v) = video {
            v.finish()?
        }
        if let Some(f) = &mut trace {
            f.flush()?
        }
        if let Some(d) = &desktop {
            d.summary()
        }
        if art.summary() == 0 && o.replay_pack {
            return Err("No user textures decoded during the replay".into());
        }
        if interpolated > 0 || o.interpolation {
            println!("interpolated={interpolated}");
        }
        println!("completed={completed} direct={} interpreted={} unmapped={} audio_samples={audio} pcm_sha256={}",s.recompiled_instructions,s.interpreted_instructions,s.memory.fault_summary().len(),if hash_audio{format!("{:x}",pcm.finalize())}else{"off".to_string()});
        if s.recompiled_instructions == 0 && completed > scene.start {
            return Err("No direct execution".into());
        }
        Ok(menu.and_then(|m| m.end).unwrap_or(End::Quit))
    })
}
fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    ::mido::support::run("Demonica", env!("CARGO_PKG_VERSION"), run);
}
