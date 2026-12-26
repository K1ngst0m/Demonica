//! Controller and pointer navigation for Mido's texture library.
//! Only the main thread commits an installation, after explicit confirmation.
use super::{Artwork, Browser, Line, Pick, Result};
use crate::packs::textures::{stage, Entry, Library, Staged};
use mido::mods::transaction::Batch;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc,
    },
};
use zakuro_gpu::Gpu;

enum Page {
    Library,
    Browse(Browser),
    Reading(
        mpsc::Receiver<std::result::Result<Staged, String>>,
        Arc<AtomicUsize>,
    ),
    Confirm(Staged),
    Edit(usize),
    Remove(usize),
}
pub(super) struct Manager {
    library: Library,
    page: Page,
}

fn line(label: impl Into<String>, value: &str) -> Line {
    Line(label.into(), value.into(), false)
}
fn active(lib: &Library) -> Option<&Entry> {
    lib.packs.iter().find(|p| p.enabled)
}

impl Manager {
    pub fn open(root: &Path) -> Result<Self> {
        Ok(Self {
            library: Library::read(root)?,
            page: Page::Library,
        })
    }

    pub fn title(&self) -> &'static str {
        match &self.page {
            Page::Library => "TEXTURE PACKS",
            Page::Browse(_) => "SELECT ZIP OR FOLDER",
            Page::Reading(..) => "CHECKING TEXTURES",
            Page::Confirm(s) if self.library.existing(&s.entry).is_some() => "UPDATE PACK?",
            Page::Confirm(_) => "INSTALL PACK?",
            Page::Remove(_) => "REMOVE PACK?",
            Page::Edit(_) => "PACK SETTINGS",
        }
    }

    pub fn rows(&self, art: &Artwork) -> Vec<Line> {
        match &self.page {
            Page::Library => {
                let mut rows = vec![line("Install or update", ">")];
                for p in &self.library.packs {
                    let state = if !p.enabled {
                        "Off"
                    } else if p.selected() == 0 {
                        "Filtered"
                    } else if art.counts(p).is_some() {
                        "Active"
                    } else {
                        "Inactive"
                    };
                    rows.push(line(&p.name, state));
                }
                rows
            }
            Page::Browse(b) => b
                .rows()
                .into_iter()
                .map(|(k, v)| Line(k, v, false))
                .collect(),
            Page::Reading(..) => vec![line("Cancel import", "")],
            Page::Confirm(s) => vec![
                line("Cancel", ""),
                line(
                    &s.entry.name,
                    if self.library.existing(&s.entry).is_some() {
                        "Update"
                    } else {
                        "Install"
                    },
                ),
            ],
            Page::Remove(i) => vec![
                line("Keep installed", ""),
                line(&self.library.packs[*i].name, "Remove"),
            ],
            Page::Edit(i) => {
                let p = &self.library.packs[*i];
                let mut rows = vec![line(
                    &p.name,
                    if p.enabled { "Enabled" } else { "Disabled" },
                )];
                for (cat, n) in &p.counts {
                    rows.push(line(
                        cat.label(),
                        &format!(
                            "{}   {}",
                            n,
                            if p.disabled.contains(cat) {
                                "Off"
                            } else {
                                "On"
                            }
                        ),
                    ));
                }
                rows.push(line("Remove installed copy", ">"));
                rows
            }
        }
    }

    pub fn hint(&self, row: usize, art: &Artwork) -> String {
        match &self.page {
            Page::Library if row == 0 => {
                "Choose a Citra or Azahar ZIP or folder for Strange Journey Redux.".into()
            }
            Page::Library => {
                let p = &self.library.packs[row - 1];
                format!(
                    "{} selected / {} files. Open to change categories or remove.",
                    p.selected(),
                    p.counts.values().sum::<usize>()
                )
            }
            Page::Browse(b) => b.hint().into(),
            Page::Reading(_, n) => format!("Checking files ({})", n.load(Ordering::Relaxed)),
            Page::Confirm(s) if self.library.existing(&s.entry).is_some() => {
                "Replace the installed copy and keep its category settings.".into()
            }
            Page::Confirm(_) if active(&self.library).is_some() => {
                "Activating this pack will turn off the current one.".into()
            }
            Page::Confirm(s) => format!(
                "{} textures. Both campaigns share the installation.",
                s.entry.selected()
            ),
            Page::Remove(_) => "Your original files and saves will stay untouched.".into(),
            Page::Edit(i) => {
                let p = &self.library.packs[*i];
                if row == p.counts.len() + 1 {
                    return "Only the installed copy will be removed.".into();
                }
                if !p.enabled {
                    return if active(&self.library).is_some() {
                        "Enabling this pack will turn off the current one."
                    } else {
                        "Enable this pack to use the selected categories."
                    }
                    .into();
                }
                if p.selected() == 0 {
                    return "All categories are off.".into();
                }
                match art.counts(p) {
                    Some((keys, decoded)) => format!(
                        "Indexed {keys}, loaded {decoded}. Matching files override DS artwork."
                    ),
                    None => "Inactive. Check installed files or resume and toggle with F7.".into(),
                }
            }
        }
    }

    fn read(&mut self, root: PathBuf, source: PathBuf) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let count = Arc::new(AtomicUsize::new(0));
        let progress = Arc::downgrade(&count);
        std::thread::Builder::new()
            .name("texture-import".into())
            .spawn(move || {
                let result = stage(&root, &source, |n| {
                    let Some(p) = progress.upgrade() else {
                        return false;
                    };
                    p.store(n, Ordering::Relaxed);
                    true
                });
                let _ = tx.send(result.map_err(|err| err.to_string()));
            })?;
        self.page = Page::Reading(rx, count);
        Ok(())
    }

    pub fn reading(&self) -> bool {
        matches!(self.page, Page::Reading(..))
    }

    pub fn poll(&mut self) -> Option<Result<()>> {
        let Page::Reading(rx, _) = &self.page else {
            return None;
        };
        let result = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err("Import interrupted".into()),
            Ok(result) => result,
        };
        self.page = Page::Library;
        Some(
            result
                .map(|s| self.page = Page::Confirm(s))
                .map_err(Into::into),
        )
    }

    // Cancel always wins over a queued confirm or an unfinished import.
    pub fn back(&mut self, row: &mut usize) -> Result<bool> {
        let (page, dest) = match &mut self.page {
            Page::Library => return Ok(true),
            Page::Edit(i) => (Page::Library, *i + 1),
            Page::Remove(i) => (Page::Edit(*i), self.library.packs[*i].counts.len() + 1),
            Page::Browse(b) => match b.back()? {
                Pick::Stay(n) => {
                    *row = n;
                    return Ok(false);
                }
                _ => (Page::Library, 0),
            },
            _ => (Page::Library, 0),
        };
        self.page = page;
        *row = dest;
        Ok(false)
    }

    pub fn choose(
        &mut self,
        row: &mut usize,
        root: &Path,
        art: &mut Artwork,
        gpu: &mut Gpu,
    ) -> Result<()> {
        let mut next = self.library.clone();
        let mut staged = None;
        match &mut self.page {
            Page::Library => {
                self.page = if *row == 0 {
                    Page::Browse(Browser::open(root, true)?)
                } else {
                    Page::Edit(*row - 1)
                };
                *row = 0;
                return Ok(());
            }
            Page::Browse(b) => {
                match b.select(*row)? {
                    Pick::Stay(n) => {
                        *row = n;
                        return Ok(());
                    }
                    Pick::Exit => self.page = Page::Library,
                    Pick::Open(path) => self.read(root.to_owned(), path)?,
                }
                *row = 0;
                return Ok(());
            }
            Page::Reading(..) | Page::Confirm(_) | Page::Remove(_) if *row == 0 => {
                self.back(row)?;
                return Ok(());
            }
            Page::Reading(..) => return Ok(()),
            Page::Confirm(_) => {
                let Page::Confirm(s) = std::mem::replace(&mut self.page, Page::Library) else {
                    unreachable!()
                };
                let old = next.existing(&s.entry);
                *row = 0;
                next.add(s.entry.clone(), old);
                staged = Some(s);
            }
            Page::Remove(i) => {
                next.packs.remove(*i);
                self.page = Page::Library;
                *row = 0;
            }
            Page::Edit(i) => {
                let p = &mut next.packs[*i];
                if *row == 0 {
                    if p.enabled {
                        p.enabled = false;
                    } else {
                        next.activate(*i);
                    }
                } else if let Some(&cat) = p.counts.keys().nth(*row - 1) {
                    if !p.disabled.remove(&cat) {
                        p.disabled.insert(cat);
                    }
                } else {
                    self.page = Page::Remove(*i);
                    *row = 0;
                    return Ok(());
                }
            }
        }
        let mut batch = Batch::new(root);
        next.publish(root, &self.library, staged, &mut batch)?;
        let change = active(&self.library) != active(&next);
        if change {
            art.reload(root, active(&next), gpu)?;
        }
        if let Err(err) = batch.finish() {
            if change {
                art.reload(root, active(&self.library), gpu)?;
            }
            return Err(err);
        }
        self.library = next;
        Ok(())
    }
}
