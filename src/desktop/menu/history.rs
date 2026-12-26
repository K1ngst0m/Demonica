//! Inspect individual slots, but always restore the complete campaign together.
use super::{language::Language, Line, VISIBLE};
use crate::{
    backups::{
        self,
        import::{self, Import, Source},
        Slot,
    },
    campaign::Campaign,
    End,
};
use mido::{
    i18n as t,
    mods::browser::{Browser, Pick},
    saves, Result,
};
use std::path::PathBuf;

const PAGE: usize = VISIBLE - 4; // Back up now, import, previous, next
struct Record {
    id: String,
    date: String,
    slots: Option<Vec<Slot>>,
}
enum Page {
    Dates,
    Sources,
    Browse(Browser),
    Preview {
        index: usize,
        import: Import,
        confirm: bool,
    },
    Slots(usize),
    Confirm(usize),
}
pub(super) struct History {
    data: PathBuf,
    campaign: Campaign,
    ids: Vec<String>,
    sources: Vec<Source>,
    first: usize,
    visible: Vec<Record>,
    page: Page,
    message: Option<&'static str>,
}
fn date(id: &str) -> String {
    id.split_once('-')
        .and_then(|(ns, _)| ns.parse::<u64>().ok())
        .and_then(|n| chrono::DateTime::from_timestamp((n / 1_000_000_000) as i64, 0))
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format("%Y-%m-%d  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| id.chars().take(19).collect())
}

fn slot_rows<'a>(l: &Language, action: &str, slots: impl Iterator<Item = &'a Slot>) -> Vec<Line> {
    let mut lines = vec![Line::Setting(l.text(action), String::new(), false)];
    for s in slots {
        let mut label = if s.number == 0 {
            l.text("Field Save")
        } else {
            l.text("File {}").replace("{}", &format!("{:02}", s.number))
        };
        if s.clear {
            label.push_str("    ");
            label.push_str(&l.text(t::CLEAR_DATA));
        }
        lines.push(Line::Setting(
            format!("{}     Lv.{}", label, s.level),
            s.duration(),
            false,
        ));
    }
    lines
}

impl History {
    pub fn open(data: PathBuf, campaign: Campaign) -> Result<Self> {
        let ids = saves::list(&data)?.into_iter().rev().collect();
        let mut h = Self {
            data,
            campaign,
            ids,
            sources: vec![],
            first: 0,
            visible: Vec::new(),
            page: Page::Dates,
            message: None,
        };
        h.load(0);
        Ok(h)
    }
    fn load(&mut self, first: usize) {
        self.first = first;
        self.visible = self
            .ids
            .iter()
            .skip(first)
            .take(PAGE)
            .map(|id| Record {
                id: id.clone(),
                date: date(id),
                slots: backups::preview(&self.data, self.campaign, id).ok(),
            })
            .collect();
    }
    fn start(&self) -> usize {
        2 + usize::from(self.first != 0)
    }
    pub fn title(&self) -> &str {
        match self.page {
            Page::Dates => t::SAVE_BACKUPS,
            Page::Sources => t::IMPORT_SAVES,
            Page::Browse(_) => "Choose save folder",
            Page::Preview { confirm: true, .. } => match self.campaign {
                Campaign::Redux => "Replace all Redux slots?",
                Campaign::ClassicPreview => "Replace all Classic slots?",
            },
            Page::Preview { .. } => t::PREVIEW_SAVES,
            Page::Slots(i) => &self.visible[i].date,
            Page::Confirm(_) => t::RESTORE_BACKUP_PROMPT,
        }
    }
    pub fn rows(&self, l: &Language) -> Vec<Line> {
        let row = |s: &str| Line::Setting(l.text(s), String::new(), false);
        match self.page {
            Page::Dates => {
                let mut lines = vec![row(t::BACK_UP_SAVE_FILES), row(t::IMPORT_SAVES)];
                if self.first > 0 {
                    lines.push(row(t::NEWER_BACKUPS));
                }
                for record in &self.visible {
                    let Some(slots) = &record.slots else {
                        lines.push(Line::Setting(
                            record.date.clone(),
                            l.text("Unavailable"),
                            false,
                        ));
                        continue;
                    };
                    let latest = slots.iter().max_by_key(|s| s.seconds).unwrap();
                    lines.push(Line::Setting(
                        format!(
                            "{}     {}",
                            record.date,
                            if slots.len() == 1 {
                                l.text("1 slot")
                            } else {
                                l.text("{} slots").replace("{}", &slots.len().to_string())
                            }
                        ),
                        format!("Lv.{}   {}", latest.level, latest.duration()),
                        false,
                    ));
                }
                if self.first + self.visible.len() < self.ids.len() {
                    lines.push(row(t::OLDER_BACKUPS));
                }
                lines
            }
            Page::Sources => {
                let mut lines = vec![row("Choose save folder")];
                for (i, source) in self.sources.iter().enumerate() {
                    let Source::Emulator(profile) = source else {
                        lines.push(Line::Setting(
                            "Demonica".into(),
                            l.text(super::label(self.campaign)),
                            false,
                        ));
                        continue;
                    };
                    let id = profile.file_name().unwrap_or_default().to_string_lossy();
                    let app = profile
                        .ancestors()
                        .nth(4)
                        .and_then(|x| x.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("");
                    let app = match app {
                        "azahar-emu" | "Azahar" => "Azahar",
                        "citra-emu" | "Citra" => "Citra",
                        _ => "Nintendo 3DS",
                    };
                    lines.push(Line::Setting(
                        format!("{app}   {}", i + 1),
                        id.chars().take(12).collect(),
                        false,
                    ));
                }
                lines
            }
            Page::Browse(ref b) => b
                .rows()
                .into_iter()
                .map(|(k, v)| Line::Setting(l.path(&k), v, false))
                .collect(),
            Page::Preview { confirm: true, .. } => vec![row("Cancel"), row(t::IMPORT_AND_RESTART)],
            Page::Preview { ref import, .. } => slot_rows(l, t::IMPORT_SAVES, import.slots()),
            Page::Slots(i) => slot_rows(
                l,
                "Restore all slots…",
                self.visible[i].slots.iter().flatten(),
            ),
            Page::Confirm(i) => vec![
                row("Cancel"),
                Line::Setting(
                    l.text(t::RESTORE_AND_RESTART),
                    self.visible[i].date.clone(),
                    false,
                ),
            ],
        }
    }
    pub fn hint(&self, row: usize, l: &Language) -> String {
        l.text(match self.page {
            Page::Sources if row==0 && self.campaign==Campaign::Redux => "Choose a Demonica user folder or a Citra or Azahar sdmc folder.",
            Page::Sources if row==0 => "Choose the Classic user folder with its original campaign marker.",
            Page::Sources => return self.sources[row-1].path().to_string_lossy().into_owned(),
            Page::Browse(ref b) => return l.path(b.hint()),
            Page::Preview {confirm:true,..} => t::IMPORT_WARNING,
            Page::Preview {..} if self.campaign==Campaign::ClassicPreview => "This replaces all Classic slots, including the field save. Redux saves stay separate.",
            Page::Preview {..} => "This replaces all Redux slots, including the field save. Classic saves stay separate.",
            Page::Dates if row==1 => "Close the other game first. Preview saves from another installation before importing.",
            Page::Dates if row == 0 => self
                .message
                .unwrap_or("Copy saved progress only. Save in the game first."),
            Page::Dates
                if row >= self.start()
                    && self
                        .visible
                        .get(row - self.start())
                        .is_some_and(|r| r.slots.is_none()) =>
            {
                "Cannot use this backup. Check its files and game mode."
            }
            Page::Dates => "Select a date to see all slots. The longest play time is shown here.",
            Page::Slots(_) => "Restoring replaces every slot, including the field save.",
            Page::Confirm(_) => t::UNSAVED_PROGRESS_WILL_BE_LOST_LABEL,
        })
    }
    pub fn back(&mut self, row: &mut usize) -> Result<bool> {
        match self.page {
            Page::Dates => return Ok(true),
            Page::Sources => {
                self.page = Page::Dates;
                *row = 1;
            }
            Page::Browse(ref mut b) => match b.back()? {
                Pick::Stay(n) => *row = n,
                _ => {
                    self.page = Page::Sources;
                    *row = 0;
                }
            },
            Page::Preview {
                index,
                ref mut confirm,
                ..
            } => {
                if *confirm {
                    *confirm = false;
                    *row = 0;
                } else {
                    self.page = Page::Sources;
                    *row = index + 1;
                }
            }
            Page::Slots(i) => {
                self.page = Page::Dates;
                *row = self.start() + i;
            }
            Page::Confirm(i) => {
                self.page = Page::Slots(i);
                *row = 0;
            }
        }
        Ok(false)
    }
    fn preview_source(&mut self, index: usize) -> Result<()> {
        let source = &self.sources[index];
        let import = Import::read(source, &self.data, self.campaign).map_err(|_| match source {
            Source::Emulator(_) => t::BAD_SOURCE,
            Source::Demonica(_) => "Cannot read this profile. Close the other game and choose a different folder for the same campaign.",
        })?;
        self.page = Page::Preview {
            index,
            import,
            confirm: false,
        };
        Ok(())
    }
    pub fn choose(&mut self, row: &mut usize) -> Result<Option<End>> {
        self.message = None;
        match self.page {
            Page::Dates if *row == 0 => {
                if backups::backup(&self.data)?.is_some() {
                    *self = Self::open(self.data.clone(), self.campaign)?;
                    self.message = Some(t::SAVED_FILES_BACKED_UP);
                } else {
                    self.message = Some(t::NO_SAVES_TO_BACK_UP_YET);
                }
            }
            Page::Dates if *row == 1 => {
                self.sources = import::discover(&self.data, self.campaign);
                self.page = Page::Sources;
                *row = usize::from(!self.sources.is_empty());
            }
            Page::Sources if *row == 0 => {
                self.page = Page::Browse(Browser::open(&self.data, true)?);
            }
            Page::Sources => {
                self.preview_source(*row - 1)?;
                *row = 0;
            }
            Page::Browse(ref mut browser) => match browser.select(*row)? {
                Pick::Stay(n) => *row = n,
                Pick::Exit => {
                    self.page = Page::Sources;
                    *row = 0;
                }
                Pick::Open(dir) => {
                    let sources = import::locate(&dir, self.campaign)?;
                    if sources.is_empty() {
                        return Err(if self.campaign == Campaign::ClassicPreview {
                            "No Classic saves found."
                        } else {
                            t::BAD_SOURCE
                        }
                        .into());
                    }
                    self.sources = sources;
                    if self.sources.len() == 1 {
                        self.preview_source(0)?;
                        *row = 0;
                    } else {
                        self.page = Page::Sources;
                        *row = 1;
                    }
                }
            },
            Page::Preview {
                ref import,
                ref mut confirm,
                index,
            } => {
                if *confirm && *row == 1 {
                    match import.stage(&self.data, self.campaign) {
                        Ok(stage) => return Ok(Some(End::Import(stage))),
                        Err(e) => {
                            self.page = Page::Sources;
                            *row = index + 1;
                            return Err(e);
                        }
                    }
                } else if *row == 0 {
                    *confirm = !*confirm;
                }
            }
            Page::Dates if *row < self.start() => {
                self.load(self.first - PAGE);
                *row = self.start();
            }
            Page::Dates => {
                let i = *row - self.start();
                match self.visible.get(i) {
                    None => {
                        self.load(self.first + PAGE);
                        *row = self.start();
                    }
                    Some(r) if r.slots.is_some() => {
                        self.page = Page::Slots(i);
                        *row = 0;
                    }
                    _ => (),
                }
            }
            Page::Slots(i) if *row == 0 => {
                self.page = Page::Confirm(i);
                *row = 0;
            }
            Page::Slots(_) => (),
            Page::Confirm(_) if *row == 0 => {
                self.back(row)?;
            }
            Page::Confirm(i) => {
                *row = 0;
                return backups::prepare(&self.data, self.campaign, &self.visible[i].id)
                    .map(|s| Some(End::Restore(s)));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restore_defaults_to_cancel_and_preview_rows_are_read_only() -> Result<()> {
        let d = tempfile::tempdir()?;
        let mut h = History::open(d.path().into(), Campaign::Redux)?;
        let l = Language::new("en");
        let mut row = 0;
        h.choose(&mut row)?;
        assert_eq!(h.hint(row, &l), l.text(t::NO_SAVES_TO_BACK_UP_YET));
        h.visible.push(Record {
            id: String::new(),
            date: String::new(),
            slots: Some(vec![Slot {
                number: 7,
                level: 66,
                clear: true,
                seconds: 94390,
            }]),
        });
        row = h.start();
        h.choose(&mut row)?;
        row = 1;
        assert!(h.choose(&mut row)?.is_none());
        assert!(matches!(h.page, Page::Slots(_)));
        row = 0;
        h.choose(&mut row)?;
        assert!(matches!(h.page, Page::Confirm(_)));
        assert!(matches!(&h.rows(&l)[row], Line::Setting(text,_,_) if text=="Cancel"));
        assert!(h.choose(&mut row)?.is_none());
        assert!(matches!(h.page, Page::Slots(_)));
        assert!(!h.back(&mut row)?);
        assert_eq!(row, h.start());
        assert!(h.back(&mut row)?);
        Ok(())
    }
}
