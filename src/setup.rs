//! Game selection and the per-campaign save boundary. Art packs are transient.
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

fn pick() -> Result<Option<PathBuf>> {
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

pub struct Game {
    pub path: PathBuf,
    pub code: Vec<u8>,
    pub ds: Option<Cartridge>,
}

pub fn game(o: &Options) -> Result<Option<Game>> {
    if o.prepare {
        println!("progress 0.1 Checking Strange Journey Redux (USA)");
    }
    let explicit = o.game.is_some();
    let path = if let Some(p) = &o.game {
        p.clone()
    } else if std::env::args_os().len() == 1 {
        let data = o.data()?;
        if let Ok(saved) = fs::read_to_string(data.join("game.path")) {
            let path = PathBuf::from(saved);
            if let Ok(code) = redux::verify(&path) {
                return Ok(Some(Game {
                    path,
                    code,
                    ds: None,
                }));
            }
        }
        let Some(path) = pick()? else { return Ok(None) };
        std::path::absolute(path)?
    } else {
        return Err("Supply --game PATH. See --help".into());
    };
    let code = redux::verify(&path).inspect_err(|e| {
        if o.prepare {
            println!(
                "wrong-input game {}",
                e.to_string().replace(['\n', '\r'], " ")
            );
        }
    })?;
    let ds =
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
            })?;
    if o.prepare {
        let data = o.data()?;
        let _session = o.campaign.session(&data)?;
        atomic(
            &data,
            "setup.json",
            &format!(
                "{{\"campaign\":\"{}\",\"usa\":\"{}\",\"version\":\"{}\"}}\n",
                o.campaign.id(),
                redux::CODE,
                env!("CARGO_PKG_VERSION")
            ),
        )?;
        println!("progress 1 Ready");
    } else if !explicit {
        let data = o.data()?;
        let _session = o.campaign.session(&data)?;
        atomic(
            &data,
            "game.path",
            path.to_str().ok_or("Invalid file name")?,
        )?;
    }
    Ok(Some(Game { path, code, ds }))
}
