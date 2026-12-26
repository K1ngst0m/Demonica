//! Game selection and the per-campaign save boundary. The two campaigns share installed texture packs.
use crate::{ds::Cartridge, options::Options, redux};
use mido::Result;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub(crate) fn atomic(data: &Path, name: &str, content: &str) -> Result<()> {
    fs::create_dir_all(data)?;
    let mut f = tempfile::NamedTempFile::new_in(data)?;
    f.write_all(content.as_bytes())?;
    f.as_file().sync_all()?;
    f.persist(data.join(name))?;
    Ok(())
}

fn pick_redux() -> Result<Option<PathBuf>> {
    use sdl3::dialog::{self, DialogError, DialogFileFilter};
    use std::sync::mpsc::{channel, RecvTimeoutError};
    let sdl = sdl3::init()?;
    let _video = sdl.video()?;
    let mut events = sdl.event_pump()?;
    let (tx, rx) = channel();
    let cb: dialog::DialogCallback = Box::new(move |result, _| {
        let _ = tx.send(match result {
            Ok(files) => Ok(files.into_iter().find(|p| !p.as_os_str().is_empty())),
            Err(DialogError::Canceled) => Ok(None),
            Err(e) => Err(e.to_string()),
        });
    });
    dialog::show_open_file_dialog(
        &[DialogFileFilter {
            name: "Strange Journey Redux (USA)",
            pattern: "3ds;cci;cia",
        }],
        None::<PathBuf>,
        false,
        None,
        cb,
    )
    .map_err(|e| e.to_string())?;
    loop {
        events.pump_events();
        match rx.recv_timeout(std::time::Duration::from_millis(20)) {
            Ok(ret) => return Ok(ret?),
            Err(RecvTimeoutError::Timeout) => (),
            Err(_) => return Err("File dialog closed unexpectedly".into()),
        }
    }
}

pub(crate) enum Choice<T> {
    File(PathBuf, T),
    UseRedux,
    Cancel,
}

pub(crate) enum GamePrompt {
    Redux,
    RetryRedux,
    Ds,
    LauncherDs,
}

fn choose_redux(o: &Options) -> Result<Choice<Vec<u8>>> {
    // A fullscreen or handheld launch must be usable without a desktop mouse.
    let prompt = if o.fullscreen || mido::pacing::steam_deck() {
        GamePrompt::Redux
    } else {
        match pick_redux() {
            Ok(None) => return Ok(Choice::Cancel),
            Ok(Some(path)) => {
                let path = std::path::absolute(path)?;
                match redux::verify(&path) {
                    Ok(code) => return Ok(Choice::File(path, code)),
                    Err(e) => {
                        log::warn!("Rejected game image: {e}");
                        GamePrompt::RetryRedux
                    }
                }
            }
            Err(e) => {
                log::warn!("Could not open the system file picker: {e}");
                GamePrompt::Redux
            }
        }
    };
    crate::desktop::menu::pick_game(o, prompt, redux::verify)
}

pub struct Game {
    pub picked: bool,
    pub path: PathBuf,
    pub code: Vec<u8>,
    pub ds: Option<Cartridge>,
}

pub fn game(o: &mut Options) -> Result<Option<Game>> {
    if o.prepare {
        println!("progress 0.1 Checking Strange Journey Redux (USA)");
    }
    let standalone = o.use_saved_game();
    let mut remember = None;
    let mut picked = false;
    let (path, code) = if let Some(path) = &o.game {
        let code = redux::verify(path).inspect_err(|e| {
            if o.prepare {
                println!(
                    "wrong-input game {}",
                    e.to_string().replace(['\n', '\r'], " ")
                );
            }
        })?;
        (path.clone(), code)
    } else if standalone {
        // The base cartridge belongs to both campaigns. Keep the legacy path.
        let dir = o.preferences_dir()?.join("redux");
        if let Some(game) = fs::read_to_string(dir.join("game.path"))
            .ok()
            .map(PathBuf::from)
            .and_then(|p| redux::verify(&p).ok().map(|code| (p, code)))
        {
            game
        } else {
            let Choice::File(path, code) = choose_redux(o)? else {
                return Ok(None);
            };
            picked = true;
            remember = Some(dir);
            (path, code)
        }
    } else {
        return Err("Supply --game PATH. See --help".into());
    };
    // The launcher lets players change Campaign and Artwork after Setup.
    // It owns the input paths, so only offer a way back or an explicit switch.
    let launcher_prompt = o.ds.is_none() && o.can_prompt() && crate::options::launcher().is_some();
    let ds = if standalone || launcher_prompt {
        let saved = o.ds.as_deref().and_then(|p| Cartridge::open(p).ok());
        if saved.is_none() && o.needs_ds() {
            picked = true;
            let prompt = if launcher_prompt {
                GamePrompt::LauncherDs
            } else {
                GamePrompt::Ds
            };
            match crate::desktop::menu::pick_game(o, prompt, |p| Cartridge::open(p))? {
                Choice::Cancel => return Ok(None),
                Choice::File(path, ds) => {
                    atomic(
                        &o.preferences_dir()?,
                        "ds.path",
                        path.to_str().ok_or("Invalid DS file name")?,
                    )?;
                    Some(ds)
                }
                Choice::UseRedux => {
                    // The user chose a different profile before any save directory
                    // was selected. Never mount Classic files under Redux rules.
                    crate::settings::return_to_redux(&o.preferences_dir()?)?;
                    o.campaign = crate::campaign::Campaign::Redux;
                    o.art = crate::ds::art::Art::Redux;
                    o.ds = None;
                    None
                }
            }
        } else {
            saved
        }
    } else {
        o.ds.as_deref()
            .map(Cartridge::open)
            .transpose()
            .inspect_err(|e| {
                if o.prepare {
                    println!(
                        "wrong-input ds {}",
                        e.to_string().replace(['\n', '\r'], " ")
                    );
                }
            })?
    };
    // Validate before opening a save session or staging either package.
    // Point the Launcher to the optional DS input that this profile needs.
    if ds.is_none() && o.needs_ds() {
        let reason = "Choose the original US Strange Journey .nds file, or switch both Campaign and Artwork to Redux.";
        println!("wrong-input ds {reason}");
        return Err(reason.into());
    }
    if o.prepare {
        let data = o.data()?;
        let _session = o.campaign.session(&data)?;
        let _library = crate::packs::lock(o, &data)?;
        let root = o.preferences_dir()?;
        let mut batch = mido::mods::transaction::Batch::new(&root);
        if let Some(path) = &o.textures {
            crate::packs::textures::install_into(&root, path, &mut batch).inspect_err(|e| {
                println!(
                    "wrong-input textures {}",
                    e.to_string().replace(['\r', '\n'], " ")
                );
            })?;
        }
        if let Some(archive) = &o.package {
            println!("progress 0.7 Checking mod package");
            let mut install = || -> Result<()> {
                let donor = if o.campaign == crate::campaign::Campaign::ClassicPreview {
                    Some(crate::ds::rules::mount(
                        ds.as_ref().ok_or("Missing DS game")?,
                        &path,
                        &data,
                    )?)
                } else {
                    None
                };
                crate::packages::Options::new(o, &path, &data, donor)?.install(archive, &mut batch)
            };
            install().inspect_err(|e| {
                println!(
                    "wrong-input mod {}",
                    e.to_string().replace(['\n', '\r'], " ")
                )
            })?;
        }
        let mut receipt = tempfile::NamedTempFile::new_in(&root)?;
        serde_json::to_writer(
            receipt.as_file_mut(),
            &serde_json::json!({
                "campaign": o.campaign.id(), "usa": redux::CODE, "version": env!("CARGO_PKG_VERSION")
            }),
        )?;
        receipt.as_file().sync_all()?;
        batch.publish(&root.join("setup.json"), receipt)?;
        batch.finish()?;
        println!("progress 1 Ready");
    } else if let Some(data) = remember {
        atomic(
            &data,
            "game.path",
            path.to_str().ok_or("Invalid file name")?,
        )?;
    }
    Ok(Some(Game {
        path,
        code,
        ds,
        picked,
    }))
}
