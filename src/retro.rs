//! Optional, casual RetroAchievements. Classic changes game rules and
//! does not run the DS program. Never identify that campaign as DS.
use crate::{campaign::Campaign, Options, Result};
use std::{
    ffi::{c_char, c_int, c_void, CString},
    fs,
    io::{BufRead, IsTerminal},
    path::Path,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Play,
    Login,
    Logout,
}
type Reader = unsafe extern "C" fn(u32, *mut u8, u32, *mut c_void) -> u32;
unsafe extern "C" {
    fn rl_ach_init(console: *const c_char, reader: Reader, data: *mut c_void) -> c_int;
    fn rl_ra_enable(name: *const c_char, version: *const c_char) -> c_int;
    fn rl_ra_set_data_dir(dir: *const c_char);
    fn rl_ra_load_game_file(path: *const c_char);
    fn rl_ra_login(user: *const c_char, password: *const c_char);
    fn rl_ra_status() -> c_int;
    fn rl_ach_frame();
    fn rl_ach_shutdown();
}

pub fn status() -> Option<&'static str> {
    // The library returns OFF when no session has been initialized.
    match unsafe { rl_ra_status() } {
        1 => Some("RetroAchievements / Sign in"),
        2 => Some("RetroAchievements / Signing in"),
        3 | 4 => Some("RetroAchievements / Loading"),
        5 => Some("RetroAchievements / Casual"),
        6 => Some("RetroAchievements / No set"),
        _ => None,
    }
}
fn eligible(o: &Options, donor: bool, data: &Path) -> bool {
    matches!(o.ra, Mode::Play | Mode::Login)
        && !o.verify
        && !o.prepare
        && !o.console
        && !o.headless
        && o.replay.is_none()
        && o.record.is_none()
        && o.video.is_none()
        && !o.trace
        && o.frames == u64::MAX
        && o.take_over.is_none()
        && o.campaign == Campaign::Redux
        && !donor
        && !o.safe_mode
        && !zakuro_core::mods::present(data, crate::redux::USA)
        && o.boost == Default::default()
}
pub fn logout(data: &Path) -> Result<()> {
    let file = data.join("retro/retroachievements.json");
    if file.try_exists()? {
        fs::remove_file(file)?;
    }
    Ok(())
}
// rcheevos performs RAM reads on the frame thread. Expose only the
// physical FCRAM slice for this tick, never a host virtual address.
#[derive(Default)]
struct Window {
    bytes: *const u8,
    len: usize,
}
unsafe extern "C" fn read(addr: u32, out: *mut u8, n: u32, ctx: *mut c_void) -> u32 {
    if ctx.is_null() || out.is_null() || n == 0 {
        return 0;
    }
    // SAFETY: Session owns the boxed context through shutdown. Its
    // pointer is stable, and bytes is set only during the frame call.
    let w = unsafe { &*ctx.cast::<Window>() };
    let i = addr as usize;
    if w.bytes.is_null() || n as usize > w.len.saturating_sub(i) {
        return 0;
    }
    unsafe { std::ptr::copy_nonoverlapping(w.bytes.add(i), out, n as usize) };
    n
}
pub struct Session {
    window: Box<Window>,
    _main: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl Session {
    pub fn start(
        o: &Options,
        game: &Path,
        data: &Path,
        restarting: bool,
        donor: bool,
    ) -> Result<Option<Self>> {
        if !eligible(o, donor, data)
            || std::env::var_os("RL_ACH_TEST").is_some()
            || mido::support::diagnostics::enabled()
        {
            if o.ra != Mode::Off {
                eprintln!("RetroAchievements disabled for this session");
            }
            return Ok(None);
        }
        let dir = data.join("retro");
        fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if !dir.symlink_metadata()?.is_dir() {
                return Err("Invalid RetroAchievements directory".into());
            }
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        }
        let dir = CString::new(dir.to_str().ok_or("Expected UTF-8 data path")?)?;
        let rom = CString::new(game.to_str().ok_or("Expected UTF-8 game path")?)?;
        let mut client = Self {
            window: Box::default(),
            _main: Default::default(),
        };
        eprintln!("Powered by RetroAchievements (retroachievements.org) — Casual");
        // SAFETY: SDK copies identification strings synchronously. All
        // calls run on the main thread. No credentials on the command line.
        unsafe {
            rl_ach_init(
                c"3ds".as_ptr(),
                read,
                (&mut *client.window as *mut Window).cast(),
            );
            rl_ra_set_data_dir(dir.as_ptr());
            if rl_ra_enable(
                c"Demonica".as_ptr(),
                concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast(),
            ) == 0
            {
                return Err("RetroAchievements client initialization failed".into());
            }
            rl_ra_load_game_file(rom.as_ptr());
        }
        if o.ra == Mode::Login && !restarting {
            if std::io::stdin().is_terminal() {
                return Err("Use the sign-in helper to hide your password".into());
            }
            let input = std::io::stdin();
            let mut lines = input.lock().lines();
            let user = CString::new(lines.next().ok_or("Missing user")??)?;
            let password = CString::new(lines.next().ok_or("Missing password")??)?;
            unsafe {
                rl_ra_login(user.as_ptr(), password.as_ptr());
            }
        }
        Ok(Some(client))
    }
    pub fn frame(&mut self, bytes: &[u8]) {
        self.window.bytes = bytes.as_ptr();
        self.window.len = bytes.len();
        unsafe {
            rl_ach_frame();
        }
        *self.window = Window::default();
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        unsafe { rl_ach_shutdown() }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_unmodified_interactive_redux_is_eligible() {
        let profile = tempfile::tempdir().unwrap();
        let data = profile.path();
        let mut o = Options {
            ra: Mode::Play,
            frames: u64::MAX,
            ..Default::default()
        };
        assert!(eligible(&o, false, data));
        assert!(!eligible(&o, true, data));
        o.campaign = Campaign::ClassicPreview;
        assert!(!eligible(&o, false, data));
        o.campaign = Campaign::Redux;
        o.headless = true;
        assert!(!eligible(&o, false, data));
        o.headless = false;
        o.replay = Some("input".into());
        assert!(!eligible(&o, false, data));
        o.replay = None;
        o.boost.exp = 2;
        assert!(!eligible(&o, false, data));
    }
    #[test]
    fn loose_romfs_disables_the_client_before_login() {
        let profile = tempfile::tempdir().unwrap();
        let data = profile.path();
        let o = Options {
            ra: Mode::Login,
            frames: u64::MAX,
            ..Default::default()
        };
        assert!(eligible(&o, false, data));
        let dir = zakuro_core::mods::dir(data, crate::redux::USA).join("romfs");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("item.bin"), [1]).unwrap();
        assert!(!eligible(&o, false, data));
    }
    #[test]
    fn reader_rejects_overruns_and_retired_storage() {
        let ram = [1u8, 2, 3, 4];
        let mut w = Window {
            bytes: ram.as_ptr(),
            len: 4,
        };
        let mut buf = [0; 2];
        let copy = |addr, w: &mut Window, buf: &mut [u8; 2]| unsafe {
            read(addr, buf.as_mut_ptr(), 2, (w as *mut Window).cast())
        };
        assert_eq!(copy(2, &mut w, &mut buf), 2);
        assert_eq!(buf, [3, 4]);
        assert_eq!(copy(3, &mut w, &mut buf), 0);
        assert_eq!(copy(u32::MAX, &mut w, &mut buf), 0);
        assert_eq!(copy(0, &mut Window::default(), &mut buf), 0);
    }
}
