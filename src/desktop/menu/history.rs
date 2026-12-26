//! Inspect individual slots, but always restore the complete campaign together.
use super::{language::Language, Line, VISIBLE};
use crate::{
    backups::{self, Slot},
    campaign::Campaign,
};
use mido::{i18n as t, saves, Result};
use std::path::PathBuf;

const PAGE: usize = VISIBLE - 3; // Back up now, previous, next
struct Record {
    id: String,
    date: String,
    slots: Option<Vec<Slot>>,
}
enum Page {
    Dates,
    Slots(usize),
    Confirm(usize),
}
pub(super) struct History {
    data: PathBuf,
    campaign: Campaign,
    ids: Vec<String>,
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

impl History {
    pub fn open(data: PathBuf, campaign: Campaign) -> Result<Self> {
        let ids = saves::list(&data)?.into_iter().rev().collect();
        let mut h = Self {
            data,
            campaign,
            ids,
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
        1 + usize::from(self.first != 0)
    }
    pub fn title(&self) -> &str {
        match self.page {
            Page::Dates => t::SAVE_BACKUPS,
            Page::Slots(i) => &self.visible[i].date,
            Page::Confirm(_) => t::RESTORE_BACKUP_PROMPT,
        }
    }
    pub fn rows(&self, l: &Language) -> Vec<Line> {
        let row = |s: &str| Line::Setting(l.text(s), String::new(), false);
        match self.page {
            Page::Dates => {
                let mut lines = vec![row(t::BACK_UP_SAVE_FILES)];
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
            Page::Slots(i) => {
                let mut lines = vec![row("Restore all slots…")];
                for s in self.visible[i].slots.iter().flatten() {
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
    pub fn back(&mut self, row: &mut usize) -> bool {
        match self.page {
            Page::Dates => return true,
            Page::Slots(i) => {
                self.page = Page::Dates;
                *row = self.start() + i;
            }
            Page::Confirm(i) => {
                self.page = Page::Slots(i);
                *row = 0;
            }
        }
        false
    }
    pub fn choose(&mut self, row: &mut usize) -> Result<Option<saves::Prepared>> {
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
                self.back(row);
            }
            Page::Confirm(i) => {
                *row = 0;
                return backups::prepare(&self.data, self.campaign, &self.visible[i].id).map(Some);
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
        row = 1;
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
        assert!(!h.back(&mut row));
        assert_eq!(row, 1);
        assert!(h.back(&mut row));
        Ok(())
    }
}
