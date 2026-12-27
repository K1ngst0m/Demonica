//! Reflow native command, dossier and list artwork. Each interactive region
//! retains the matching coordinates on the guest's touch LCD.
use super::*;

const REVIEW_KEYS: [bool; 6] = [true, true, false, false, true, true];
const FIELD_SAVE: [u8; 3] = [171, 105, 0];
#[derive(Clone, Copy, Debug)]
pub struct FileList {
    pub focus: Option<u16>,
    pub scroll: bool,
    pub keys: [bool; 3],
}
#[derive(Default, Clone, Copy, Debug)]
pub struct CommandGrid {
    pub focus: u8,
    pub enabled: u8,
}
impl CommandGrid {
    pub fn at(self, x: u16, y: u16) -> Option<u8> {
        let (x, y) = (x.checked_sub(5)?, y.checked_sub(103)?);
        if x >= 312 || y >= 84 || x % 78 >= 76 {
            return None;
        }
        let i = (y / 42 * 4 + x / 78) as u8;
        let raised = i == self.focus || (1..75).contains(&(x % 78)) && (1..41).contains(&(y % 42));
        (raised && self.enabled & (1 << i) != 0).then_some(i)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListColumn {
    MainApp,
    SubApp,
    LabApp,
    Gear,
    Expendables,
    Skill,
    Compendium,
    Sort,
    Battle,
    Condition,
    Document,
    Source,
    Parent,
    Destination,
}

impl ListColumn {
    pub fn full_height(self) -> bool {
        self.rows() == 9
    }
    fn top(self) -> u8 {
        match self {
            Self::Sort => 19,
            Self::Battle => 93,
            Self::Parent | Self::Destination => 75,
            _ => 21,
        }
    }
    fn raised(self, row: u8) -> u8 {
        if self == Self::Gear && row == 0 {
            10
        } else {
            self.top() + 18 * row
        }
    }
    fn rows(self) -> u8 {
        match self {
            Self::Battle | Self::Sort => 5,
            Self::Parent | Self::Destination => 6,
            _ => 9,
        }
    }
}

// The parent column scrolls under its cursor. Its sixth row is always
// Confirm. The destination column has six fixed slots instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowList {
    pub column: ListColumn,
    pub focus: u8,
    pub thumb: Option<u8>,
    visible: u16,
}

impl RowList {
    // Keep the raised border of the last entry inside the crop even when
    // another row has focus. A scrollbar or a gap needs the whole sheet.
    fn sheet_height(self) -> f32 {
        let mask = self.visible | (1 << self.focus);
        if self.thumb.is_some() || !(mask + 1).is_power_of_two() {
            return 188.;
        }
        (46. + 18. * mask.ilog2() as f32).min(188.)
    }

    pub fn steps(self, target: u8) -> i8 {
        let delta = target as i8 - self.focus as i8;
        if !matches!(self.column, ListColumn::Condition | ListColumn::Compendium) {
            return delta;
        }
        // Condition groups and the password heading scroll with the rows.
        // Count selectable entries before the first input moves the list.
        let range = self.focus.min(target)..=self.focus.max(target);
        delta.signum()
            * range
                .filter(|&i| i != self.focus && self.visible & (1 << i) != 0)
                .count() as i8
    }
    pub fn row(self, x: u16, y: u16) -> Option<u8> {
        let top = u16::from(self.column.top());
        let (left, width, inset, normal) = match self.column {
            ListColumn::Sort => (83, 154, 3, 148),
            ListColumn::Source => (4, 300, 8, 292),
            ListColumn::Document
            | ListColumn::Condition
            | ListColumn::MainApp
            | ListColumn::SubApp
            | ListColumn::Battle
            | ListColumn::Gear
            | ListColumn::Expendables
            | ListColumn::Skill
            | ListColumn::Compendium
            | ListColumn::LabApp => (4, 301, 8, 292),
            ListColumn::Parent => (154, 152, 2, 148),
            ListColumn::Destination => (0, 152, 2, 148),
        };
        // NEW can extend beyond a row, including the sloped edge.
        if matches!(self.column, ListColumn::Document | ListColumn::LabApp) && x < 33 {
            for i in 0..self.column.rows() {
                let focus = self.focus == i;
                let start = top + 18 * u16::from(i) + if focus { 1 } else { 7 };
                if (focus || self.visible & (1 << i) != 0) && (start..start + 11).contains(&y) {
                    return Some(i);
                }
            }
        }
        let x = x.checked_sub(left)?;
        let hit = |top: u16, width: u16, height: u16, inset: u16| {
            let Some(j) = y.checked_sub(top).filter(|&j| j < height) else {
                return false;
            };
            let bevel = 8u16;
            (inset + bevel.saturating_sub(j)
                ..inset + width - (j + bevel + 1).saturating_sub(height))
                .contains(&x)
        };
        if hit(u16::from(self.column.raised(self.focus)), width, 22, 0) {
            return Some(self.focus);
        }
        (0..self.column.rows()).find(|&i| {
            if self.column == ListColumn::Gear && i == 0 {
                // The comparison is a real cursor stop. The grey header
                // beneath it and an off-screen route to it are not.
                return self.thumb.is_none() && hit(12, normal, 16, inset);
            }
            self.visible & (1 << i) != 0 && hit(top + 5 + 18 * u16::from(i), normal, 16, inset)
        })
    }
}

impl Grid<'_> {
    pub(super) fn row_list(&self, columns: &[ListColumn]) -> Option<RowList> {
        // Read the cyan rim and solid black interior at both ends of the
        // raised row. The unselected Confirm button has a gold rim.
        for &column in columns {
            let top = usize::from(column.top());
            let rows = column.rows();
            let probes = match column {
                ListColumn::MainApp | ListColumn::SubApp | ListColumn::LabApp => [219, 232],
                ListColumn::Sort => [98, 220],
                ListColumn::Battle => [176, 232],
                ListColumn::Source => [191, 237],
                ListColumn::Document => [249, 230],
                ListColumn::Gear => [136, 143],
                ListColumn::Expendables | ListColumn::Skill => [191, 232],
                // The compendium uses a dark row with a light divider
                // between Analyze and Cost. The password heading has none.
                ListColumn::Compendium => [191, 235],
                ListColumn::Condition => [211, 251],
                ListColumn::Parent => [174, 257],
                ListColumn::Destination => [20, 103],
            };
            let focus = (0..rows).find(|&i| {
                let y = usize::from(column.raised(i));
                probes.into_iter().all(|u| {
                    // The journal fits its cursor between adjacent rows.
                    // Documents and original LCDs still use the raised plate.
                    if column == ListColumn::Document
                        && self.rgb(u, y + 10) == [0; 3]
                        && self.rgb(u, y + 17) == [0; 3]
                    {
                        let cyan = |v| {
                            let [_, g, b] = self.rgb(u, v);
                            g > 160 && b > 170
                        };
                        if cyan(y + 4) && cyan(y + 21) {
                            return true;
                        }
                    }
                    [y, y + 21].into_iter().all(|v| {
                        let [_, g, b] = self.rgb(u, v);
                        g > 180 && b > 180
                    }) && [y + 2, y + 19]
                        .into_iter()
                        .all(|v| self.rgb(u, v) == [0; 3])
                })
            });
            if let Some(focus) = focus {
                let mut visible = 0;
                for i in 0..rows {
                    let y = usize::from(column.raised(i)) + 7;
                    let [r, g, b] = self.rgb(probes[1], y);
                    // No Demon Source scrolls off the list. Confirm stays fixed.
                    if g > 172 && b > 150
                        // Password slots are violet, including writable
                        // empty ones. Skip the dark group heading.
                        || (column == ListColumn::Compendium && r > 135 && b > 185)
                        || (column == ListColumn::Source
                            && i == 0
                            && self.rgb(237, 26) == [255, 255, 0])
                        || (column == ListColumn::Parent
                            && i == 5
                            && self.rgb(257, 170) == [255, 255, 0])
                    {
                        visible |= 1 << i;
                    }
                }
                let mut track = match column {
                    ListColumn::Gear => 53..177,
                    // The thumb behind Sort belongs to the covered list.
                    ListColumn::Sort => 0..0,
                    _ => top as u8 + 14..177,
                };
                let thumb = track.find(|&y| {
                    let [r, g, b] = self.rgb(312, usize::from(y));
                    r < 125 && g > 90 && b > 200
                });
                return Some(RowList {
                    column,
                    focus,
                    thumb,
                    visible,
                });
            }
        }
        None
    }

    // Both app lists have a NAME header and L/R tab controls. The cyan
    // ON rows also satisfy the title test until the first row scrolls.
    pub(super) fn app_list(&self, hud: Hud) -> Option<(RowList, [bool; 6])> {
        if !hud.equipment
            || !hud.stats
            || self.rgb(5, 10) != [45, 95, 159]
            || self.rgb(244, 14)[0] < 80
        {
            return None;
        }
        let keys = self.strip_keys();
        let column = match keys {
            [true, true, false, false, true, true] => ListColumn::SubApp,
            [true, true, false, false, true, false] => ListColumn::MainApp,
            _ => return None,
        };
        self.row_list(&[column]).map(|list| (list, keys))
    }
    fn lab_apps(&self, hud: Hud) -> Option<RowList> {
        if !hud.lab_header_or_shade
            || hud.tutorial_exit
            || !hud.dialogue
            || hud.stats
            || hud.tutorial
            || self.rgb(5, 10) != [45, 95, 159]
            || self.strip_keys() != [false, false, false, false, true, true]
        {
            return None;
        }
        // A single SUB APP heading and three separate column labels.
        // The quantity editor and equipment comparison have different headers.
        let ink = |x| (1..9).any(|y| self.rgb(x, y)[1] > 110);
        if (0..132).chain(187..320).any(ink)
            || ![134..141, 151..158, 161..169, 178..185]
                .into_iter()
                .all(|mut r| r.any(ink))
            || self.rgb(245, 18)[0] < 80
        {
            return None;
        }
        self.row_list(&[ListColumn::LabApp])
    }
    pub(super) fn camp_list(&self, hud: Hud) -> Option<RowList> {
        if hud.dialogue
            || hud.equipment
            || hud.level_up
            || hud.rewards.showing
            || self.rgb(5, 10) != [45, 95, 159]
            || !self.back_label()
        {
            return None;
        }
        // NAME starts after the item icon, the caster and skill icons,
        // or the compendium's portrait, level and race. Check both ends
        // of the heading so a retained list under a modal stays inert.
        let label = |x| self.rgb(x, 14)[1] > 170;
        let name = |x: usize| label(x) && label(x + 26) && !label(x + 2);
        let column = match self.strip_keys() {
            [true, true, false, false, true, true] if hud.stats && name(38) && label(263) => {
                ListColumn::Expendables
            }
            [false, false, false, false, true, true] if hud.stats && name(66) && label(267) => {
                ListColumn::Skill
            }
            [true, true, true, true, true, true] if name(120) && label(207) && label(267) => {
                ListColumn::Compendium
            }
            _ => return None,
        };
        self.row_list(&[column])
    }
    fn equipment(&self, hud: Hud) -> Option<RowList> {
        // The blue comparison just above NAME brightens slightly when
        // raised. An equipped item can also appear again in the inventory.
        if !hud.stats
            || !hud.equipment
            || hud.dialogue
            || !matches!(self.rgb(2, 14), [72..=73, 152..=153, 254..=255])
            || !matches!(self.strip_keys(), [true, true, _, _, true, _])
        {
            return None;
        }
        self.row_list(&[ListColumn::Gear])
    }
    pub(super) fn sort_list(&self, hud: Hud) -> Option<RowList> {
        // The five sort orders sit on a dimmed compendium. The ribbon
        // resembles FIELD, and its last three rows can pass the title test.
        if !hud.stats
            || hud.dialogue
            || self.rgb(5, 10) != [23, 48, 80]
            || ![92, 160, 229]
                .into_iter()
                .all(|x| self.rgb(x, 11) == [23, 109, 219])
            || self.strip_keys() != [false, false, false, false, true, true]
            || !self.back_label()
        {
            return None;
        }
        self.row_list(&[ListColumn::Sort])
    }
    pub(super) fn disembark(&self) -> bool {
        // A long destination list also has ink in all three title-menu
        // probes. The FIELD ribbon stays above the list at any length.
        [92, 160, 229]
            .into_iter()
            .all(|x| self.rgb(x, 11) == [23, 109, 219])
            && [77, 244].into_iter().all(|x| self.rgb(x, 11)[2] < 125)
    }
    pub(super) fn field_rows(&self) -> Option<ChoiceRows> {
        let rows = (31..188).step_by(18);
        let focus = rows.clone().find(|&y| {
            [y - 12, y + 9]
                .into_iter()
                .all(|j| self.rgb(224, j)[1] > 220)
                && [y - 9, y + 7].into_iter().all(|j| self.rgb(224, j)[0] < 30)
        })?;
        let last = rows.rev().find(|&y| y == focus || self.bright(224, y))?;
        Some(ChoiceRows {
            first: 31,
            focus: focus as i32,
            last: last as i32,
        })
    }
    fn advancing(&self) -> bool {
        // When a message owns the menu, the game replaces Back and
        // Confirm with a blank and Next. This lasts across the gaps between
        // two lines, even when the lower screen retains the previous list.
        let ink = |x: usize| {
            (222..234)
                .map(|y| {
                    (x + 16..x + 45)
                        .filter(|&u| self.rgb(u, y)[0] < 100)
                        .count()
                })
                .sum::<usize>()
        };
        ink(212) < 43 && ink(159) > 50 && (50..112).contains(&ink(265))
    }
    fn password_rows(&self) -> Option<usize> {
        // Compendium has seven writable password slots. Keep one empty
        // destination after the last record and always keep the cursor,
        // even when it moves further down through the unused slots.
        if !self.tag(43) {
            return None;
        }
        let last = (0..7).rev().find(|row| {
            let y = 62 + row * 18;
            (y..y + 14).any(|j| {
                (105..289).step_by(2).any(|x| {
                    let [r, g, b] = self.rgb(x, j);
                    b < 90 || g > 186 || r > 205
                })
            })
        });
        Some(last.map_or(1, |n| (n + 2).min(7)))
    }
    pub(super) fn occupied(&self, i: usize) -> bool {
        // A nameplate has a black band interrupted by the character's name.
        let x = 80 * i;
        (x + 4..x + 76).filter(|&u| self.rgb(u, 17)[2] < 89).count() > 25
    }
    pub(super) fn commands(&self) -> Option<CommandGrid> {
        // The cyan fill indicates focus. The saturated blue body separates
        // selectable controls from grey ones, blank cells and stock icons.
        let mut buttons = CommandGrid::default();
        let mut focus = None;
        for i in 0..8 {
            let (x, y) = (5 + i % 4 * 78, 102 + i / 4 * 42);
            let (mut blue, mut cyan) = (0, 0);
            for j in (y + 8..y + 34).step_by(3) {
                for u in (x + 6..x + 71).step_by(3) {
                    let [r, g, b] = self.rgb(u, j);
                    blue += usize::from(b > 235);
                    cyan += usize::from(g > 180 && r < 145 && b >= 205);
                }
            }
            if blue > 40 {
                buttons.enabled |= 1 << i;
            }
            if cyan > 55 && focus.replace(i as u8).is_some() {
                return None;
            }
        }
        buttons.focus = focus?;
        (buttons.enabled & (1 << buttons.focus) != 0).then_some(buttons)
    }
    pub(super) fn seam(&self) -> bool {
        let [r, g, b] = self.rgb(0, 10);
        b > 135 && r > 30 && g > 75 && b > g
    }
    pub(super) fn roster(&self) -> bool {
        // Frame corners on both sides of the first portrait. The border tint
        // changes for an acting, targeted or unavailable party member.
        [2, 78].into_iter().any(|x| {
            [14, 93].into_iter().all(|y| {
                let [r, g, b] = self.rgb(x, y);
                g > 127 && (b > 213 || r > 120)
            })
        }) && (0..4).any(|n| self.count(10 + n * 80..73 + n * 80, 26..90) > 100)
    }
    fn team_stock(&self) -> bool {
        // Choosing the second member dims the entire first card. At the
        // last scroll position even the stock may be empty. Use the stock
        // counter and both arrows instead of a portrait or the upper HUD.
        self.occupied(0)
            && self.stock_track()
            && (291..316).any(|x| {
                let [r, g, b] = self.rgb(x, 5);
                r < 40 && g > 208 && b > 208
            })
    }
    pub(super) fn reserve_rows(&self) -> usize {
        // A summoned member also appears as a dimmed duplicate in stock.
        // The two-row stock grid uses 100-pixel cells. Keep the whole grid
        // whenever a candidate is present, including the scroll thumb.
        for row in (0..2).rev() {
            for col in 0..3 {
                let (x, y) = (col * 101, 104 + row * 41);
                // The SUMMONED overlay crosses the portrait. Its tint
                // varies with the character, artwork and page transition.
                // Only reserves have the MP bar's two dark borders eight
                // pixels apart. Sample left of the portrait in each cell.
                let light = |u, v| self.rgb(u, v).into_iter().map(u16::from).sum::<u16>();
                let meter = (y + 23..=y + 27).any(|v| {
                    (x + 26..x + 59)
                        .filter(|&u| {
                            let edge = light(u, v).max(light(u, v + 8));
                            (1..8).any(|dy| light(u, v + dy) > edge + 128)
                        })
                        .take(22)
                        .count()
                        == 22
                });
                if meter {
                    return row + 1;
                }
            }
        }
        0
    }
    fn file_scroll(&self) -> bool {
        // The single centred field slot has no scroll bar.
        [28, 182].into_iter().all(|y| self.rgb(312, y) == [255; 3])
    }
    pub(super) fn strip_key(&self, x: usize) -> bool {
        // Look for ink above and below the dashes on unavailable keys.
        self.bright(x + 15, 222)
            && [226, 227, 233, 234]
                .into_iter()
                .any(|y| (x + 18..x + 48).step_by(2).any(|i| self.rgb(i, y)[1] < 120))
    }
    fn back_label(&self) -> bool {
        // Sample a stroke in each letter of BACK and the open space
        // inside B and C. A lit B key alone doesn't tell us its action.
        [(231, 227), (242, 232), (247, 228), (254, 228)]
            .into_iter()
            .all(|(x, y)| self.rgb(x, y)[1] < 110)
            && self.rgb(233, 228)[1] > 180
            && self.rgb(251, 230)[1] > 180
    }
    fn mission_menu(&self) -> bool {
        // The last stroke of the Mission heading and the gap beyond it
        // distinguish the one-row System and Fusion menus on the same LCD.
        (52..57).any(|x| (2..9).filter(|&y| self.rgb(x, y)[1] > 104).count() >= 4)
            && (58..86).all(|x| self.rgb(x, 5)[1] < 100)
    }
    fn mission_index(&self) -> bool {
        // The grey Objective / State header remains on the touch LCD
        // through the swap that retires the upper mission letter.
        let [r, _, b] = self.rgb(2, 14);
        r >= 80
            && b.abs_diff(r) < 52
            && self.rgb(245, 18)[0] >= 80
            && matches!(
                self.strip_keys(),
                [false, false, false, false, true, true] | [true, true, false, false, true, true]
            )
    }
    pub(super) fn strip_keys(&self) -> [bool; 6] {
        [0, 53, 106, 159, 212, 265].map(|x| self.strip_key(x))
    }
    fn file(&self) -> bool {
        // LOAD has a gold field save above the numbered files. Its dim
        // version also occurs under a modal, where the seam is dim too.
        let row = self.rgb(19, 18);
        matches!(row, [36, 76, 128] | [72, 152, 255])
            || (self.seam() && matches!(row, FIELD_SAVE | [86, 53, 0]))
            // NO DATA has no coloured badge. Its storage tag and both
            // scroll arrows survive even on a page of three empty slots.
            || (self.seam() && self.file_scroll() && self.rgb(289, 18) == [0, 255, 255])
            || (self.seam()
                && (70..76).any(|y| {
                    [7, 28, 70, 211, 280]
                        .into_iter()
                        .all(|x| self.rgb(x, y)[1] > 134)
                })
                && self.rgb(19, 18)[0] < 10
                && self.count(30..290, 22..59) < 30)
    }
    fn selected_file(&self) -> Option<usize> {
        // The slot border pulses even with a stationary cursor. Prefer
        // the lit badge and retain the border fallback for empty slots.
        let rows = [14, 72, 130];
        rows.into_iter()
            .find(|&y| matches!(self.rgb(19, y + 4), FIELD_SAVE | [72, 152, 255]))
            .or_else(|| {
                rows.into_iter()
                    .find(|&y| self.rgb(3, y + 28)[0] > self.rgb(2, y + 28)[0].saturating_add(3))
            })
    }
    fn end(&self) -> usize {
        // Whole rows only, including their slanted ends. In particular, do
        // not promote a short list into a dossier just because a key pulses.
        (15..187)
            .rev()
            .find(|&y| {
                (5..305).step_by(3).any(|x| {
                    let [r, g, b] = self.rgb(x, y);
                    r > 56 || (g > 133 && b > 185)
                })
            })
            .unwrap_or(14)
    }
    pub(super) fn idle(&self) -> bool {
        (1..187).step_by(3).all(|y| {
            (1..319).step_by(4).all(|x| {
                let [r, g, _] = self.rgb(x, y);
                r < 56 && g < 130
            })
        })
    }
}
impl Layout {
    fn background(&mut self, source: Rect) {
        self.add(true, source, 0., 0., 1.);
        let p = self.parts.last_mut().unwrap();
        p.dest = TOP;
        p.active = false;
    }
    pub(super) fn console_back(&mut self) {
        // Use the left padding of the game's own translucent help field.
        self.background([6., 190., 4., 25.]);
    }
    pub(super) fn sort_menu(&mut self, g: &Grid<'_>, list: RowList) {
        self.page = "list";
        self.row_list = Some(list);
        self.key_strip = Some(g.strip_keys());
        self.add(false, TOP, 0., 0., 1.);
        // Cover the skill plate as a whole. Keep both lines of help
        // below the last raised row and clear of the stat column.
        let k = 1.3;
        self.add(
            true,
            [82., 8., 156., 106.],
            400. - 156. * k,
            219. - 106. * k,
            k,
        );
        self.note(176., 219., 0.7);
    }
    pub(super) fn disembark(&mut self, g: &Grid<'_>) {
        self.page = "disembark";
        self.add(false, TOP, 0., 0., 1.);
        // Keep the entire deck preview beside the original list, including
        // the NEW flags on the left and the last row's raised border.
        self.add(false, [67., 24., 266., 136.], 134., 24., 1.);
        self.add(true, [72., 8., 172., 180.], 0., 30., 134. / 172.);
        self.note(0., 202., 0.83);
        if g.strip_key(53) {
            self.add(true, [53., 218., 53., 22.], 269., 202., 0.8);
        }
        if g.strip_key(212) && g.strip_key(265) {
            self.choices = g.field_rows();
            self.add(true, [212., 218., 108., 22.], 312., 202., 0.8);
        }
    }
    pub(super) fn apps(&mut self, list: RowList, keys: [bool; 6]) {
        self.page = "apps";
        self.row_list = Some(list);
        self.key_strip = Some(keys);
        // Clicking a focused sub app toggles its own ON/OFF indicator.
        // The only other mouse action here is changing tabs. Use one copy
        // of the opposite tab name beside the current title.
        let k = 232. / 320.;
        // Three rows fit below all four pieces of equipment. Keep the
        // tab at the same height switching between short app lists.
        let compact = list.sheet_height() <= 82.;
        let height = if compact { 82. } else { 188. };
        let header = 240. - (height - 12. + 30.) * k - 12.;
        if compact {
            self.add(false, TOP, 0., 0., 1.);
        } else {
            self.add(false, [0., 0., 168., 240.], 0., 0., 1.);
            self.add(false, [246., 0., 106., 84.], 168., 0., header / 84.);
            self.add(false, [234., 84., 133., header], 267., 0., 1.);
        }
        self.badge([44., 0., 232., 12.], 168., header, 1.);
        self.add(true, [69., 224., 35., 12.], 365., header, 1.);
        self.add(true, [0., 12., 320., height - 12.], 168., header + 12., k);
        self.note(168., 240. - 30. * k, k);
    }
    pub(super) fn start(&mut self) {
        self.page = "title";
        self.add(false, TOP, 0., 0., 1.);
        for i in 0..3 {
            self.add(
                true,
                [82., 48. + i as f32 * 28., 156., 26.],
                3. + i as f32 * 132.,
                185.,
                0.83,
            );
        }
    }
    pub(super) fn type_name(&mut self) {
        self.page = "name";
        self.background([7., 8., 3., 22.]);
        self.add(false, [0., 71., 400., 39.], 40., 0., 0.8);
        self.add(false, [0., 174., 400., 37.], 40., 31., 0.8);
        self.add(true, [0., 40., 320., 178.], 40., 60., 1.);
    }
    // Use a narrow empty swatch from the live console for gutters. Never
    // scale controls, text or an illustration non-uniformly.
    pub(super) fn fill(&mut self, dest: Rect) {
        self.add(true, [6., 190., 3., 25.], 0., 0., 1.);
        let p = self.parts.last_mut().unwrap();
        p.dest = dest;
        p.active = false;
    }
    fn members(&mut self, g: &Grid<'_>, x: f32, y: f32, width: f32, k: f32) {
        let count = (0..4).filter(|&i| g.occupied(i)).count() as f32;
        let mut left = x + width * 0.5 - 40. * count * k;
        for i in 0..4 {
            if g.occupied(i) {
                self.add(true, [80. * i as f32, 12., 80., 84.], left, y, k);
                left += 80. * k;
            }
        }
    }
    fn ship(&mut self, g: &Grid<'_>) {
        self.fill([0., 50., 400., 190.]);
        self.add(true, [0., 0., 320., 12.], 0., 50., 1.25);
        self.members(g, 0., 65., 400., 60. / 84.);
    }
    pub(super) fn reserves(&mut self, g: &Grid<'_>, style: Style, battle: bool) {
        self.page = if battle { "battle" } else { "deck" };
        self.console_back();
        self.reserve_picker = true;
        self.key_strip = Some(g.strip_keys());
        // The party rail and mouse targets must use the same slot indices.
        let mask = g.reserve_party(battle);
        let party = (0..4).filter(|&i| mask & (1 << i) != 0);
        let top = if battle { 0. } else { 12. };
        let card = |i: usize| [80. * i as f32, top, 80., 96. - top];
        let count = party.clone().count();
        // Keep native command availability for input, but never paint the
        // touchscreen buttons over the party or give them a separate footer.
        let stock = [0., 96., 320., 92.];
        let detail = [0., 188., 320., 30.];
        if style != Style::Immersive {
            // The original skill plate is taller in these modes.
            self.add(false, TOP, 0., 0., 2. / 3.);
            if !battle {
                self.badge([0., 0., 64., 12.], 800. / 3., 0., 5. / 6.);
                self.badge([236., 0., 84., 12.], 330., 0., 5. / 6.);
            }
            for (slot, i) in party.enumerate() {
                let x = if slot + 1 == count && count % 2 == 1 {
                    300.
                } else {
                    (800. + (slot % 2) as f32 * 200.) / 3.
                };
                self.add(
                    true,
                    card(i),
                    x,
                    (slot / 2) as f32 * 80. + top * 5. / 6.,
                    5. / 6.,
                );
            }
            let k = 0.625;
            self.add(true, stock, 0., 200. - 46. * k, k);
            self.badge(detail, 200., 200. - 15. * k, k);
            return;
        }
        if count <= 1 {
            // With just the commander, the party and stock both fit under
            // the skill list without shrinking the original status sheet.
            self.add(false, TOP, 0., 0., 1.);
            if let Some(i) = party.into_iter().next() {
                self.add(true, card(i), 330., 156., 0.875);
            }
            self.add(true, stock, 170., 179., 0.5);
            self.badge(detail, 170., 225., 0.5);
            return;
        }
        // A short party can share the right edge with the stock grid.
        // Three or four cards exactly fill the height beside the whole sheet.
        let pair = count == 2;
        let rail = if pair { 134. } else { 240. };
        let k = rail / (top + (96. - top) * count as f32);
        let left = 400. - 80. * k;
        let zoom = left / 400.;
        let edge = if pair { 400. } else { left };
        // Leave room for the grid's lower bevel and both edges of the
        // description. With four slots its rim would clip the last MP row.
        let note_scale = (edge / 320.).min((240. - 240. * zoom - 9.) / 30.);
        let note_y = (243. + 240. * zoom - 30. * note_scale) / 2.;
        self.add(false, TOP, 0., 0., zoom);
        let grid_x = if pair {
            edge - (240. * zoom - rail) * 320. / 92.
        } else {
            170. * zoom
        };
        let grid_k = (edge - grid_x) / 320.;
        let grid_y = if pair {
            rail
        } else {
            240. * zoom - 92. * grid_k
        };
        if !battle {
            self.badge([0., 0., 64., 12.], left, 0., k);
            self.badge([236., 0., 84., 12.], grid_x, grid_y - 12. * zoom, zoom);
        }
        for (n, i) in party.enumerate() {
            self.add(true, card(i), left, (top + n as f32 * (96. - top)) * k, k);
        }
        self.add(true, stock, grid_x, grid_y, grid_k);
        self.badge(detail, 0., note_y, note_scale);
    }

    fn deck(&mut self, g: &Grid<'_>, hud: Hud) {
        self.page = "deck";
        self.commands = g.commands();
        if self.commands.is_some() && g.back_label() {
            self.key_strip = Some(g.strip_keys());
        }
        if hud.mission && !hud.stats && g.mission_menu() {
            if let Some(c) = self.commands.filter(|c| matches!(c.enabled, 7 | 15)) {
                self.page = "mission-menu";
                self.scroll_hint = hud.scroll_hint;
                // Keep the current objective and its scrollable letter at
                // native size. The sender is already in the letter itself.
                self.add(false, [0., 30., 400., 21.], 0., 0., 1.);
                self.add(false, Self::BRIEFING, 0., 21., 1.);
                let w = 78. * c.enabled.count_ones() as f32;
                self.fill([0., 184., 400., 56.]);
                self.add(true, [4., 100., w, 45.], 200. - w * 0.62, 184., 1.24);
                return;
            }
        }
        self.add(false, TOP, 0., 0., 1.);
        if !hud.stats {
            // Keep the ship readout and current mission. Command positions
            // follow D-pad order; disabled commands still have a place.
            let two = self.commands.is_some_and(|c| c.enabled & 0xf0 != 0);
            let h = if two { 86. } else { 45. };
            self.ship(g);
            let n = if two {
                4
            } else {
                self.commands
                    .map_or(4, |c| (8 - c.enabled.leading_zeros()).clamp(1, 4))
            };
            let w = n as f32 * 78.;
            let k = if two { 1. } else { 1.19 };
            self.add(true, [4., 100., w, h], 200. - w * k * 0.5, 124., k);
            self.note(40., 124. + h * k, 1.);
            return;
        }
        if let Some(c) = self.commands {
            let rows = if c.enabled & 0xf0 != 0 { 86. } else { 45. };
            let k = 0.70;
            let n = if rows > 45. {
                4
            } else {
                (8 - c.enabled.leading_zeros()).clamp(1, 4)
            };
            let w = 78. * n as f32;
            self.add(true, [4., 100., w, rows], 399. - w * k, 239. - rows * k, k);
        } else {
            // Put the caster and targets next to the status of the current
            // recipient. The depleted reserve entries remain selectable only
            // through the guest, with their original scroll control.
            if g.reserve_rows() == 0 {
                let count = (0..4).filter(|&i| g.occupied(i)).count().max(1) as f32;
                let k = (224. / (count * 80.)).min(1.);
                let y = 218. - 84. * k;
                self.members(g, 176., y, 224., k);
                self.note(176., 218., 0.70);
                return;
            }
            let k = 0.70;
            let x = 400. - 320. * k;
            self.fill([x, 240. - 218. * k, 320. * k, 218. * k]);
            self.add(true, [0., 0., 320., 12.], x, 240. - 218. * k, k);
            self.members(g, x, 240. - 206. * k, 320. * k, k);
            self.add(true, [0., 96., 320., 92.], x, 240. - 122. * k, k);
            self.note(x, 240. - 30. * k, k);
        }
    }
    pub(super) fn note(&mut self, x: f32, y: f32, k: f32) {
        self.add(true, [0., 188., 320., 30.], x, y, k);
        self.parts.last_mut().unwrap().active = false;
    }
    pub(super) fn documents(&mut self, g: &Grid<'_>) -> bool {
        // Mission > Document uses the same text window as a scripted lesson.
        // Back and Page are active, Hide is not. A Lab lesson can leave an
        // almost identical shop list behind its Hide / End / Next strip.
        let keys = g.strip_keys();
        if keys != [false, false, false, false, true, true]
            || g.rgb(5, 10) != [45, 95, 159]
            || g.rgb(245, 18)[0] < 80
        {
            return false;
        }
        self.page = "documents";
        self.reader(g, keys);
        true
    }
    fn reader(&mut self, g: &Grid<'_>, keys: [bool; 6]) {
        self.console_back();
        self.row_list = g.row_list(&[ListColumn::Document]);
        // Short Extra Mission lists give their unused rows to the letter.
        // Keep the full index during transitions and while scrolling.
        let rows = self.row_list.map_or(9, |list| {
            let mask = list.visible | (1 << list.focus);
            if list.thumb.is_none() && (mask + 1).is_power_of_two() {
                mask.count_ones() as u8
            } else {
                9
            }
        });
        // Read down the left column then down the right. The heading
        // takes one slot. L and R lead to the same tab, so show it once.
        let left = rows / 2;
        let k = 0.625;
        self.badge([76., 0., 168., 11.], 2., 0., 0.9);
        if keys[1] {
            self.add(true, [69., 224., 35., 12.], 157., 0., 1.);
        }
        // The raised row extends four pixels into the previous row.
        // Send the overlap, including its NEW badge, to the owning column.
        let split = 21. + 18. * f32::from(left);
        let raised = self.row_list.is_some_and(|list| list.focus == left);
        let cut = if raised { split } else { split + 4. };
        if left > 0 {
            self.add(true, [0., 21., 306., cut - 21.], 2., 12., k);
        }
        let end = 25. + 18. * f32::from(rows);
        self.add(
            true,
            [0., cut, 306., end - cut],
            198.,
            0.75 + (cut - split) * k,
            k,
        );
        let y = 12.5 + (split - 17.) * k;
        if rows == 9 {
            self.add(true, [306., 24., 14., 164.], 391., 0., k);
            self.parts.last_mut().unwrap().dest[3] = y;
        }
        // Keep the letter, scrollbar and Y + direction hint together.
        // Extend only the game's outermost trim into the side gutters.
        let scale = (240. - y) / 240.;
        let gap = (400. - 400. * scale) / 2.;
        self.add(false, TOP, gap, y, scale);
        for (x, edge) in [(0., 0.), (400. - gap, 399.)] {
            self.add(false, [edge, 0., 1., 240.], x, y, scale);
            self.parts.last_mut().unwrap().dest[2] = gap;
        }
        self.key_strip = Some(keys);
    }
    pub(super) const BRIEFING: Rect = [0., 77., 400., 163.];
    pub(super) const MISSION_BODY: Rect = [13., 80., 387., 142.];

    // Keep the selected title, client and reward at native size across
    // both panes. The index and the letter never share a hit region.
    fn journal(&mut self, g: &Grid<'_>, hud: Hud) {
        self.page = "mission-transition";
        self.console_back();
        self.add(false, [0., 0., 400., 72.], 0., 0., 1.);
        self.add(
            false,
            Self::MISSION_BODY,
            184.,
            104.,
            216. / Self::MISSION_BODY[2],
        );
        if hud.scroll_hint {
            self.add(false, [0., 224., 400., 16.], 184., 188., 216. / 400.);
        }
        let keys = g.strip_keys();
        let live = hud.mission && g.rgb(5, 10) == [45, 95, 159];
        let rows = g.row_list(&[ListColumn::Document]);
        if live {
            self.page = "mission-log";
            self.scroll_hint = hud.scroll_hint;
            self.key_strip = Some(keys);
            self.row_list = rows;
        }
        // Main missions are available before the Extra tab unlocks.
        self.badge([99., 0., 122., 11.], 6., 80., 0.96);
        if keys[1] {
            self.add(true, [69., 224., 35., 12.], 136., 79., 1.);
        }
        let k = 177. / 320.;
        let focus = rows.map(|r| r.focus).or_else(|| {
            // The black plate is already visible underneath the fading
            // blue tint, before its bright outline becomes interactive.
            (0..9).find(|&i| {
                let y = 28 + usize::from(i) * 18;
                g.rgb(230, y)[2] < 32 && g.rgb(230, y + 11)[2] < 32
            })
        });
        // Reserve identical footprints for the small and focused faces.
        // Keep the gap outside both the row and its hit area.
        for i in 0..9 {
            if focus != Some(i) && g.rgb(230, 28 + usize::from(i) * 18)[1] < 120 {
                continue;
            }
            let y = 25. + 18. * f32::from(i);
            self.add(true, [0., y, 305., 18.], 3., 97. + 13.5 * f32::from(i), k);
        }
        if rows.is_some_and(|r| r.thumb.is_some()) {
            self.add(true, [306., 24., 14., 164.], 3. + 306. * k, 97., k);
            self.parts.last_mut().unwrap().dest[3] = 118.;
        }
        if !live {
            for part in &mut self.parts {
                part.active = false;
            }
        }
    }
    fn mission(&mut self, g: &Grid<'_>) {
        self.page = "mission";
        // Keep the full scrolling letter, stamp and scroll thumb on one
        // plane. The right side of the client/offer header is the index.
        self.add(false, TOP, 0., 0., 1.);
        let h = (g.end() + 3).clamp(116, 188) as f32;
        let k = (80. / h).min(0.68);
        self.add(true, [0., 0., 320., h], 400. - 320. * k, 0., k);
    }
    // The two header bands below the money contain the mission and
    // client. Use the divider beside the moon for the slot and time.
    pub(super) fn file_header(&mut self, y: f32) {
        self.badge([3., y, 298., 14.], 96., 16., 1.);
    }
    pub(super) fn file_choice(width: f32) -> (f32, f32) {
        // Place Yes/No beside the sender and above the letter body.
        // Keep the right-hand scroll thumb clear.
        (380. - width, 96.)
    }
    fn files(&mut self) {
        self.page = "files";
        // The file browser owns the foreground, including the scrollbar.
        self.add(false, TOP, 0., 0., 1.);
        self.parts.last_mut().unwrap().alpha = 60;
        // Include the instruction and the separate Delete, Back and Confirm
        // buttons. A click on a slot only moves the cursor.
        self.add(true, LOWER, 40., 0., 1.);
    }
    pub(super) fn camp(&mut self, g: &Grid<'_>, list: RowList, hud: Hud) {
        self.page = "list";
        self.row_list = Some(list);
        self.key_strip = Some(g.strip_keys());
        self.add(false, TOP, 0., 0., 1.);
        if hud.style == Style::Immersive
            && matches!(list.column, ListColumn::Skill | ListColumn::Expendables)
        {
            // The inventory and skill pages have no comparison column.
            // They can extend to the edge of the stat bars.
            let k = 232. / 320.;
            let h = list.sheet_height();
            self.add(true, [0., 0., 320., h], 168., 240. - (h + 30.) * k, k);
            self.note(168., 240. - 30. * k, k);
        } else if hud.stats {
            self.status_list();
        } else {
            // Empty password slots have no upper status sheet.
            self.add(true, [0., 0., 320., 188.], 40., 11., 1.);
            self.note(40., 199., 1.);
        }
    }
    fn status_list(&mut self) {
        let k = 0.68;
        let x = 400. - 320. * k;
        self.add(true, [0., 0., 320., 188.], x, 240. - 218. * k, k);
        self.note(x, 240. - 30. * k, k);
    }
    fn document(&mut self, g: &Grid<'_>, hud: Hud) {
        self.page = "dossier";
        self.add(false, TOP, 0., 0., 1.);
        let profile = g.rgb(5, 189)[2] > 155 && g.rgb(10, 201)[2] > 120;
        if hud.search && g.tag(14) {
            if !hud.stats {
                return;
            }
            // In Analyze, the light-blue stock block is often completely
            // vacant. Keep both active rows low and clear of the creature.
            let stock = (128..185).any(|y| {
                (5..315).step_by(3).any(|x| {
                    let [r, _, b] = g.rgb(x, y);
                    b < 100 || r > 183
                })
            });
            let h = if stock { 188. } else { 114. };
            let k = if stock { 0.57 } else { 0.62 };
            let x = 400. - 320. * k;
            self.add(true, [0., 0., 320., h], x, 240. - (h + 30.) * k, k);
            self.note(x, 240. - 30. * k, k);
        } else if let Some(rows) = g.password_rows() {
            let k = 0.68;
            let x = 400. - 320. * k;
            // With no registered demon there is no artwork behind these
            // slots. Let the player see and pick any of the seven positions.
            let h = if hud.stats {
                (62. + rows as f32 * 18.).min(188.)
            } else {
                188.
            };
            let y = 240. - (h + 30.) * k;
            self.add(true, [0., 0., 304., h], x, y, k);
            self.add(true, [304., 0., 16., 188.], x + 304. * k, y, k);
            self.parts.last_mut().unwrap().dest[3] = h * k;
            if hud.stats {
                self.note(x, 240. - 30. * k, k);
            } else {
                // Show the guest's empty-record message where the missing
                // status would be. The list still owns the whole right side.
                self.badge([0., 188., 175., 30.], 3., 114., 1.);
            }
        } else if hud.skill_panel && profile && g.strip_keys() == REVIEW_KEYS {
            // Profile and Alignment still have L/R navigation and A FUSE.
            self.fusion_panel(218., REVIEW_KEYS);
        } else if hud.stats {
            // Profile, base/custom list and Analyze share the large portrait
            // and status plate. Only their right-hand data changes.
            let k = 0.68;
            if profile {
                let keys = g.strip_keys();
                if keys == [true, true, false, false, true, false] {
                    self.key_strip = Some(keys);
                }
                self.add(
                    true,
                    [0., 0., 320., 218.],
                    400. - 320. * k,
                    240. - 218. * k,
                    k,
                );
            } else {
                self.status_list();
            }
        } else if hud.search
            && (g.tag(36)
                || (g.rgb(5, 10) == [45, 95, 159]
                    && g.rgb(245, 18)[0] >= 80
                    && g.strip_keys() == [false, false, true, false, true, false]))
        {
            // ENEMY scrolls out when the cursor reaches stock. The title,
            // name header and the Help toggle remain visible.
            self.page = "condition";
            // Keep the enemy and the actual room behind it intact. Fit
            // the four party columns above the two-line status explanation.
            self.parts.pop();
            self.console_back();
            self.add(false, [0., 0., 400., 147.], 0., 0., 1.);
            self.add(false, [88., 147., 224., 11.], 0., 147., 1.);
            self.add(false, [44., 158., 312., 82.], 0., 158., 224. / 312.);
            self.note(0., 217., 0.7);
            self.add(true, [0., 12., 320., 176.], 224., 143.2, 0.55);
            self.badge([72., 0., 176., 12.], 224., 131.2, 1.);
            self.row_list = g.row_list(&[ListColumn::Condition]);
            let keys = g.strip_keys();
            if keys[2] {
                self.add(true, [122., 224., 35., 12.], 365., 131.2, 1.);
            }
            self.key_strip = Some(keys);
        } else {
            self.add(true, [0., 0., 320., 218.], 40., 11., 1.);
        }
    }
    pub(super) fn sheet(&mut self, g: &Grid<'_>, hud: Hud) {
        if hud.level_up
            || g.advancing()
            || hud.stats && hud.dialogue && g.rgb(2, 14) != [72, 152, 255]
        {
            self.page = "message";
            self.add(false, TOP, 0., 0., 1.);
        } else if hud.mission && !hud.dialogue && g.mission_index() {
            // The fading index can look like the first party portrait.
            self.journal(g, hud);
        } else if let Some(list) = g.lab_apps(hud) {
            self.page = "list";
            self.key_strip = Some(g.strip_keys());
            self.row_list = Some(list);
            // Keep the money, total and speaker visible throughout selection.
            self.add(false, TOP, 0., 0., 1.);
            let k = 214. / 320.;
            self.add(true, [0., 0., 320., 188.], 186., 31., k);
            self.note(186., 31. + 188. * k, k);
        } else if let Some(list) = g.equipment(hud) {
            self.page = "list";
            self.key_strip = Some(g.strip_keys());
            self.row_list = Some(list);
            self.add(false, TOP, 0., 0., 1.);
            // Keep the candidate rows stationary as the last item lifts
            // or the cursor wraps to the equipped comparison.
            let last = (list.visible | (1 << list.focus)).ilog2();
            let h = if list.thumb.is_some() {
                188.
            } else {
                44. + 18. * last as f32
            };
            let k = 0.595;
            let x = 400. - 320. * k;
            self.add(true, [0., 0., 320., h], x, 240. - (h + 30.) * k, k);
            self.note(x, 240. - 30. * k, k);
        } else if !hud.search && g.seam() && g.team_stock() {
            self.reserves(g, hud.style, false);
        } else if g.seam()
            && !hud.search
            && g.rgb(19, 18)[0] < 110
            // The command grid and names can return before the first
            // portrait's border finishes lighting up.
            && (g.roster() || g.occupied(0) && g.count(10..73, 26..90) > 250
                && (hud.stats || g.commands().is_some()))
        {
            self.deck(g, hud);
        } else if g.file() {
            self.files();
        } else if hud.mission && g.rgb(2, 14)[0] > 80 {
            self.mission(g);
        } else {
            let end = g.end();
            // A retracting header keeps the previous category's help text.
            // The thin blue rule only returns to y=10 with the new help.
            // The compendium's magenta password tab also fades in after
            // its heading; hidden rows must not count as filled slots.
            let rule = g.rgb(5, 10);
            let [r, green, b] = g.rgb(32, 48);
            let fading = green < 48 && b > 110 && b < 220 && r > 55 && r < 145;
            if hud.stats
                && (rule == [72, 152, 255]
                    || (hud.equipment && rule != [45, 95, 159] && rule != [23, 48, 80])
                    || (end > 133 && fading && !hud.equipment))
            {
                self.add(false, TOP, 0., 0., 1.);
                return;
            }
            let scroll = g.count(306..320, 25..185) > 22 && g.count(303..320, 120..180) > 8;
            // A raised sixth row reaches y=134 instead of y=131. Keep the
            // same review viewport and A FUSE hit area as the glow pulses.
            let review = (hud.skill_panel && !hud.equipment && (26..=137).contains(&end))
                .then(|| g.strip_keys())
                .filter(|keys| *keys == REVIEW_KEYS);
            let source_skills = !hud.stats
                && !hud.search
                && g.count(0..42, 0..10) > 22
                && g.count(278..320, 0..10) > 22
                && g.strip_keys() == [true, true, false, false, true, false];
            if source_skills {
                // PREV/NEXT switch the source's skill details back to
                // the source list. Confirm is disabled on this tab.
                self.page = "list";
                self.add(false, TOP, 0., 0., 1.);
                if hud.style == Style::Immersive {
                    self.sources(g, g.strip_keys(), true);
                } else {
                    self.fusion_panel(137., g.strip_keys());
                }
            } else if (end > 133 && review.is_none()) || scroll {
                self.document(g, hud);
            } else {
                self.page = "list";
                let keys = g.strip_keys();
                if keys[4] {
                    self.key_strip = Some(keys);
                }
                self.add(false, TOP, 0., 0., 1.);
                let gear = g.rgb(2, 14) == [72, 152, 255];
                let h = (end + 5).clamp(46, 137) as f32;
                if hud.equipment && gear {
                    // The blue line is the currently equipped comparison.
                    // Keep the last signed delta at x207 in view.
                    let k = 0.595;
                    let x = 400. - 320. * k;
                    if !hud.dialogue {
                        let start = 240. - (h + 30.) * k;
                        self.add(true, [0., 0., 320., h], x, start, k);
                        self.note(x, start + h * k, k);
                    }
                } else if hud.skill_panel {
                    // The lower inheritance rows include the names, source
                    // portraits and costs. They replace the six repeated names.
                    let x = 218.;
                    // Reserve whole rows and leave the moon visible.
                    let h = if review.is_some() {
                        29. + ((end - 14) / 18).clamp(1, 6) as f32 * 18.
                    } else {
                        h
                    };
                    let y = if review.is_some() { 75. } else { 80. };
                    let caption = (400. - x) / 320.;
                    self.add(true, [0., 0., 320., 12.], x, y, caption);
                    // Leave the inherited skill mark and full MP column
                    // intact. The middle of the name cell can be blank.
                    let last = (150..224)
                        .rev()
                        .find(|&u| {
                            (26..h as usize).any(|j| {
                                let [r, green, b] = g.rgb(u, j);
                                let [a, c, d] = g.rgb(224, j);
                                r.abs_diff(a) > 60 || green.abs_diff(c) > 60 || b.abs_diff(d) > 60
                            })
                        })
                        .map_or(150., |u| (u + 4).min(224) as f32);
                    let scale = (182. / (last + 96.)).min(0.74);
                    let table = (h - 12.).max(54. / scale);
                    let top = y + caption * 12.;
                    let gap = 182. / scale - 96.;
                    self.add(true, [0., 12., gap, table], x, top, scale);
                    self.add(
                        true,
                        [224., 12., 96., table],
                        400. - 96. * scale,
                        top,
                        scale,
                    );
                    let help = top + table * scale;
                    self.note(x, help, caption);
                    // The final skill review is the only notice of A FUSE
                    // before the Yes/No question. Wait for the first row.
                    if let Some(keys) = review {
                        self.fusion_strip(keys, x, help + 30. * caption, caption);
                    }
                } else if hud.stats {
                    let k = 0.70_f32;
                    let k = if hud.equipment {
                        k.min(89. / (h + 30.))
                    } else {
                        k
                    };
                    let y = 240. - (h + 30.) * k;

                    self.add(true, [0., 0., 320., h], 400. - 320. * k, y, k);
                    self.note(400. - 320. * k, 240. - k * 30., k);
                } else if hud.dialogue && h > 80. {
                    // Use the cabinet to Irving's left. Cut only the clear
                    // part of the name column. Both quantity arrows and the
                    // cost continue to map into the original right column.
                    let gap = (134..184).all(|u| {
                        (26..h as usize).all(|j| {
                            let [r, green, b] = g.rgb(u, j);
                            let [a, c, d] = g.rgb(184, j);
                            r.abs_diff(a) < 50 && green.abs_diff(c) < 50 && b.abs_diff(d) < 50
                        })
                    });
                    let start = if gap { 184. } else { 134. };
                    let k = 143. / (454. - start);
                    let y = 136. - (h - 12.) * k;
                    let offset = start - 134.;
                    self.add(true, [offset, 0., 320. - offset, 12.], 0., y - 12. * k, k);
                    self.add(true, [0., 12., 134., h - 12.], 0., y, k);
                    self.add(true, [start, 12., 320. - start, h - 12.], 134. * k, y, k);
                    self.note(0., 136., 0.65);
                } else {
                    // The two lab staff are directly below the money strip.
                    // Put the goods at counter height, clear of their faces.
                    let base = if hud.dialogue { 154. } else { 236. };
                    let k = ((base - 85.) / (h + 30.)).min(0.75);
                    self.add(
                        true,
                        [0., 0., 320., h],
                        200. - 160. * k,
                        base - (h + 30.) * k,
                        k,
                    );
                    self.note(200. - 160. * k, base - 30. * k, k);
                }
            }
        }
    }
    fn fusion_panel(&mut self, h: f32, keys: [bool; 6]) {
        // Keep the warning or both lines of help with the selected row.
        // Profile and Alignment already extend through the help area.
        let x = 209.;
        let k = 191. / 320.;
        let end = if h == 218. { 22. } else { 52. };
        self.add(true, [0., 0., 320., h], x, 204. - (h + end) * k, k);
        if h < 218. {
            self.note(x, 204. - 52. * k, k);
        }
        self.fusion_strip(keys, x, 204. - 22. * k, k);
    }
    fn fusion_strip(&mut self, keys: [bool; 6], x: f32, y: f32, scale: f32) {
        self.add(true, [0., 218., 320., 22.], x, y, scale);
        self.key_strip = Some(keys);
    }
    // The upper dialogue and the lower NEXT key arrive and leave at
    // different times. Keep the menu hidden across both edges, but don't
    // forward a click on a stale NEXT to the first live command.
    pub(super) fn menu_message(&mut self, g: &Grid<'_>, dialogue: bool) -> bool {
        let next = g.advancing();
        if !dialogue && !next {
            return false;
        }
        self.page = "message";
        if next && dialogue {
            self.add(true, [266., 218., 54., 22.], 346., 218., 1.);
            self.key_strip = Some(NEXT_ONLY);
        }
        true
    }
    pub(super) fn parents(&mut self, g: &Grid<'_>, hud: Hud) {
        self.add(false, TOP, 0., 0., 1.);
        if self.menu_message(g, hud.dialogue) {
            return;
        }
        self.page = "fusion-list";
        let keys = g.strip_keys();
        let source = [2, 154, 301]
            .into_iter()
            .all(|i| (90..110).contains(&g.rgb(i, 16)[0]));
        let inherit = keys == [false, false, true, true, true, true];
        if source || inherit {
            self.row_list = g.row_list(if source {
                &[ListColumn::Source]
            } else {
                &[ListColumn::Parent, ListColumn::Destination]
            });
            if hud.style == Style::Immersive {
                if source {
                    self.sources(g, keys, false);
                } else {
                    self.inheritance(keys);
                }
                return;
            }
            let h = if source {
                (g.end() + 5).clamp(46, 188) as f32
            } else {
                188.
            };
            self.fusion_panel(h, keys);
            return;
        }
        if let Some(grid) = g.partners(keys) {
            self.partner_sheet(grid, keys);
            return;
        }
        let result = g.count(305..320, 19..187) > 18;
        let x = 209.;
        let k = 191. / 320.;
        let h = if result {
            75.
        } else {
            let last = (16..187)
                .rev()
                .find(|&j| (0..298).filter(|&i| g.rgb(i, j)[2] < 48).count() > 10)
                .unwrap_or(60);
            (last + 3).clamp(64, 187) as f32
        };
        let y = 207. - h * k;
        let more = result && ((18..47).chain(114..185)).any(|v| g.count(4..300, v..v + 1) > 8);
        if more || h > 80. {
            // Additional results or parent rows must stay navigable.
            self.add(true, [0., 0., 320., 188.], x, 207. - 188. * k, k);
        } else if result {
            self.add(true, [0., 0., 320., 12.], x, y, k);
            self.add(true, [0., 48., 304., 63.], x, y + 12. * k, k);
            self.add(true, [304., 14., 16., 174.], x + 304. * k, y + 12. * k, k);
            self.parts.last_mut().unwrap().dest[3] = 63. * k;
        } else {
            self.add(true, [0., 0., 320., h], x, y, k);
        }
    }
    pub(super) fn program(&mut self, g: &Grid<'_>) {
        self.page = "fusion";
        self.add(false, TOP, 0., 0., 1.);
        let parents = g.count(125..275, 118..215) > 300;
        if parents {
            for n in [0., 1.] {
                self.add(
                    true,
                    [118. + 80. * n, 13., 80., 205.],
                    3. + 332. * n,
                    42.,
                    0.77,
                );
            }
        } else {
            self.add(true, [0., 0., 118., 218.], 0., 37., 0.62);
            self.parts.last_mut().unwrap().alpha = 198;
        }
    }
    pub(super) fn notice(&mut self, g: &Grid<'_>) {
        self.add(false, TOP, 0., 0., 1.);
        if g.count(30..285, 0..48) > 10
            && g.count(4..70, 0..52) < 8
            && g.count(260..318, 0..52) < 8
            && g.count(75..120, 18..44) > 9
        {
            self.page = "destination";
            self.add(true, [0., 0., 320., 49.], 16., 39., 0.57);
            self.add(true, [0., 188., 320., 30.], 0., 213., 0.9);
        } else if g.rgb(8, 116)[2] < 65
            && g.rgb(311, 116)[2] < 65
            && (105..132).any(|y| {
                (45..278)
                    .step_by(3)
                    .filter(|&x| g.rgb(x, y)[1] > 136)
                    .count()
                    > 5
            })
        {
            self.page = "notice";
            self.add(true, [0., 103., 320., 34.], 40., 103., 1.);
            self.parts.last_mut().unwrap().active = false;
        }
    }
}

// Carry only information still needed by the next decision. A camera
// transition must never inherit a previous page's viewport or touch map.
#[derive(Default)]
pub struct PageFlow {
    frames: super::panel::Cache,
    deck: bool,
    journal: Option<u64>,
    camp: Option<u64>,
    orders: super::orders::Orders,
    team: super::action::Team,
    reward: bool,
    file: Option<(Screen, usize, u64)>,
}
impl PageFlow {
    pub fn advance(&mut self, plan: &mut Layout, bottom: &Screen, frame: u64, hud: Hud) {
        let grid = Grid(bottom);
        // The reward labels disappear between two party members. Do not
        // promote the carried skill into a new, interactive menu.
        if plan.page == "analysis" || hud.level_up {
            self.reward = true;
        } else if plan
            .row_list
            .is_some_and(|l| l.column == ListColumn::Compendium)
        {
            // A moving password heading can pass the analysis probe before
            // the compendium cursor arrives. Its live list ends that hold.
            self.reward = false;
        } else if self.reward && matches!(plan.page, "list" | "dossier") && !hud.search {
            plan.parts.clear();
            plan.add(false, TOP, 0., 0., 1.);
            plan.page = "message";
        } else if !matches!(plan.page, "message") {
            self.reward = false;
        }
        self.orders.advance(plan, &grid, frame, hud);
        self.team.advance(plan, &grid, frame, hud);
        if self.file.as_ref().is_some_and(|(source, _, last)| {
            frame > *last + 24 || source.1 != bottom.1 || source.2 != bottom.2
        }) {
            self.file = None;
        }
        let file_dialogue = self.file.is_some() && hud.mission && hud.dialogue;
        // The white panel crosses the middle of the browser before the
        // choices appear. Its edges briefly look like the ship's roster.
        if file_dialogue && matches!(plan.page, "deck" | "dossier") {
            plan.commands = None;
            plan.parts.clear();
            plan.files();
        }
        if self.deck && hud.mission && !hud.dialogue && plan.page == "scene" && grid.roster() {
            plan.page = "deck-transition";
            plan.ship(&grid);
            for p in &mut plan.parts {
                p.active = false;
            }
        }
        // The letter slides across the upper LCD while the lower LCD
        // independently clears its index. Keep the last *composed* page
        // until both are ready, never its controls. Bound the hold when
        // leaving for a different menu or sampling sparse replay frames.
        if matches!(plan.page, "mission-log" | "mission-menu") {
            self.journal = Some(frame);
        } else if self.journal.is_some_and(|last| frame <= last + 16)
            && !hud.dialogue
            && !hud.search
            && !hud.tutorial
            && !hud.stats
            // The dimmed mission index can match the pixel signature of
            // the scanner during a tab swap. A real scan has live map draws.
            && (matches!(
                plan.page,
                "scene" | "mission-transition" | "list" | "dossier" | "deck" | "deck-transition"
            ) || (plan.page == "scan" && !hud.map && !hud.scanning))
            && !(plan.page == "deck" && plan.commands.is_some() && !grid.mission_index())
        {
            *plan = Layout::empty("mission-transition");
        } else {
            self.journal = None;
        }
        // On the way to and from the skill list the upper LCD briefly
        // exposes the mission letter behind the menu. The lower LCD can
        // already show a list while its help still belongs to the deck.
        // Keep the outgoing picture only across this non-interactive gap.
        if plan
            .row_list
            .is_some_and(|l| matches!(l.column, ListColumn::Skill | ListColumn::Expendables))
            || (plan.page == "deck"
                && !hud.stats
                && plan
                    .commands
                    .is_some_and(|c| c.focus == 0 && c.enabled & 0xf0 != 0))
        {
            self.camp = Some(frame);
        } else if self.camp.is_some_and(|last| frame <= last + 16)
            && hud.style == Style::Immersive
            && !hud.stats
            && !hud.dialogue
            && !hud.search
            && !hud.tutorial
            && !hud.map
            && matches!(plan.page, "scene" | "list")
            && plan.row_list.is_none()
        {
            *plan = Layout::empty("camp-transition");
        } else {
            self.camp = None;
        }
        self.deck = matches!(plan.page, "deck" | "deck-transition");
        if plan.page == "files" {
            // The modal sheet can cover the whole selected slot. Keep the
            // actual highlighted file header, including a scrolled selection.
            if hud.dialogue {
                plan.file_list = None;
                // Preserve the clean header before the overlay brightens
                // the selected row. Covered slots must lose their hits.
                for part in &mut plan.parts {
                    part.active = false;
                }
            } else {
                let selected = grid.selected_file();
                if grid.seam() {
                    plan.file_list = Some(FileList {
                        focus: selected.map(|y| ((y - 14) / 58) as u16),
                        scroll: grid.file_scroll(),
                        keys: [159, 212, 265].map(|x| grid.strip_key(x)),
                    });
                }
                self.file = selected.map(|y| (bottom.clone(), y, frame));
            }
        } else if plan.page == "file-confirm" || (file_dialogue && plan.page == "choice") {
            // A single centred FIELD SAVE has no visible first-row badge
            // beneath the question. Use the last highlighted slot instead.
            if let Some((source, y, last)) = self.file.as_mut() {
                *last = frame;
                if let Some(layer) = &mut plan.painted {
                    if plan.page != "file-confirm" {
                        // A centred field slot initially looks like a
                        // generic choice. Move its hit area with its pixels.
                        if let Some(p) = plan.parts.iter_mut().find(|p| p.lower && p.active) {
                            let (x, cy) = Layout::file_choice(p.dest[2]);
                            p.dest[0] = x;
                            p.dest[1] = cy - p.dest[3] * 0.5;
                        }
                        plan.page = "file-confirm";
                    }
                    let line = 4 * source.1 as usize * (source.2 as usize / 240);
                    let data = Arc::make_mut(&mut layer.0);
                    data[..line * 14].copy_from_slice(&source.0[*y * line..(*y + 14) * line]);
                    plan.parts.retain(|p| !p.lower || p.source[1] != 14.);
                    plan.file_header(0.);
                }
            }
        } else if plan.page != "scene"
            && plan.page != "dossier"
            && !(plan.page == "choice" && plan.choices.is_none())
        {
            self.file = None;
        }
        self.frames.apply(plan, &grid, hud.style, frame);
        // Move the locator after the bevel has been generated in LCD space.
        // Its visible rectangles also serve as the pointer hit targets.
        if hud.viewport != crate::field::Viewport::default() {
            for part in &mut plan.parts {
                if !part.lower && part.source == TOP && part.dest == TOP {
                    part.dest = hud.viewport.rect();
                } else if part.lower && matches!(plan.page, "field" | "field-message") {
                    part.dest[0] -= hud.viewport.dx;
                    part.dest[1] -= hud.viewport.dy;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcd() -> Screen {
        (Arc::new(vec![0u8; 320 * 240 * 4]), 320, 240)
    }
    fn pixel(s: &mut Screen, x: usize, y: usize, rgb: [u8; 3]) {
        Arc::make_mut(&mut s.0)[(320 * y + x) * 4..][..3].copy_from_slice(&rgb);
    }

    use zakuro_core::services::hid::PadState as Pad;
    #[test]
    fn expanded_field_moves_the_minimap_hit_area_with_its_frame() {
        let mut hud = Hud::default();
        hud.viewport = crate::field::Viewport::fit((1680, 720));
        let mut plan = Layout::empty("field");
        plan.add(false, TOP, 0., 0., 1.);
        plan.compass(Style::Immersive, Minimap::Nearby, false);
        PageFlow::default().advance(&mut plan, &lcd(), 1, hud);
        assert_eq!(plan.parts[0].dest, hud.viewport.rect());
        assert!(plan.inset(-72., 75.));
        assert!(!plan.inset(80., 75.));
        let mut plan = Layout::empty("field");
        plan.add(false, TOP, 0., 0., 1.);
        plan.compass(Style::Immersive, Minimap::Off, false);
        PageFlow::default().advance(&mut plan, &lcd(), 2, hud);
        assert!(!plan.inset(-72., 75.));
    }

    #[test]
    fn lab_app_rows_do_not_take_over_a_lesson_or_purchase_prompt() {
        let mut lcd = lcd();
        for x in 0..320 {
            pixel(&mut lcd, x, 10, [45, 95, 159]);
            pixel(&mut lcd, x, 16, [98, 103, 109]);
        }
        pixel(&mut lcd, 245, 18, [98, 103, 109]);
        for x in [135, 152, 162, 180] {
            pixel(&mut lcd, x, 6, [7, 124, 255]);
        }
        for x in [212, 265] {
            pixel(&mut lcd, x + 15, 222, [255; 3]);
        }
        for x in [219, 232] {
            for y in [129, 150] {
                pixel(&mut lcd, x, y, [160, 255, 255]);
            }
        }
        let mut hud = Hud::default();
        hud.lab_header_or_shade = true;
        hud.dialogue = true;
        let grid = Grid(&lcd);
        let plan = Layout::new(&lcd, false, false, hud, false);
        assert_eq!(plan.page, "list");
        let rows = plan.row_list.unwrap();
        assert_eq!((rows.column, rows.focus), (ListColumn::LabApp, 6));
        let (x, y) = plan.touch(192., 124.).unwrap();
        assert_eq!(rows.row(x, y), Some(6));
        assert!(plan.touch(360., 22.).is_none());
        assert!(plan.touch(220., 188.).is_none());
        hud.tutorial = true;
        assert!(grid.lab_apps(hud).is_none());
        hud.tutorial = false;
        pixel(&mut lcd, 265 + 15, 222, [0; 3]);
        assert!(Grid(&lcd).lab_apps(hud).is_none());
    }

    #[test]
    fn back_label_needs_both_the_strokes_and_the_spaces() {
        let mut s = lcd();
        assert!(!Grid(&s).back_label());
        pixel(&mut s, 233, 228, [255; 3]);
        pixel(&mut s, 251, 230, [232; 3]);
        assert!(Grid(&s).back_label());
        pixel(&mut s, 247, 228, [255; 3]);
        assert!(!Grid(&s).back_label());
    }

    #[test]
    fn sort_keeps_the_last_option_and_ignores_the_covered_list() {
        let mut s = lcd();
        let mut hud = Hud::default();
        hud.stats = true;
        pixel(&mut s, 5, 10, [23, 48, 80]);
        for x in [92, 160, 229] {
            pixel(&mut s, x, 11, [23, 109, 219]);
        }
        for x in [212, 265] {
            pixel(&mut s, x + 15, 222, [255; 3]);
        }
        pixel(&mut s, 233, 228, [255; 3]);
        pixel(&mut s, 251, 230, [232; 3]);
        for x in [98, 220] {
            for y in [91, 112] {
                pixel(&mut s, x, y, [120, 255, 255]);
            }
            for y in [26, 44, 62, 80] {
                pixel(&mut s, x, y, [240; 3]);
            }
        }
        pixel(&mut s, 97, 28, [239; 3]);
        let plan = Layout::new(&s, false, false, hud, false);
        let list = plan.row_list.unwrap();
        assert_eq!((list.column, list.focus), (ListColumn::Sort, 4));
        let hit = |x, y| plan.touch(x, y).and_then(|(u, v)| list.row(u, v));
        assert_eq!(hit(280., 108.), Some(0));
        assert_eq!(hit(280., 190.), Some(4));
        assert_eq!(hit(280., 217.), Some(4));
        assert_eq!(hit(280., 225.), None);
        assert_eq!(hit(190., 170.), None);
        pixel(&mut s, 5, 10, [45, 95, 159]);
        assert!(Grid(&s).sort_list(hud).is_none());
    }

    #[test]
    fn camp_rows_require_live_labels_and_exclude_group_headings_and_prompts() {
        let mut hud = Hud::default();
        hud.stats = true;
        for (column, name, cost, keys, probe) in [
            (ListColumn::Expendables, 38, 263, 0b11_0011, 232),
            (ListColumn::Skill, 66, 267, 0b11_0000, 232),
            (ListColumn::Compendium, 120, 267, 0b11_1111, 235),
        ] {
            let mut s = lcd();
            pixel(&mut s, 5, 10, [45, 95, 159]);
            pixel(&mut s, 233, 228, [255; 3]);
            pixel(&mut s, 251, 230, [232; 3]);
            for i in 0..6 {
                if keys & (1 << i) != 0 {
                    pixel(&mut s, i * 53 + 15, 222, [255; 3]);
                }
            }
            for x in [name, name + 26, cost, 207] {
                pixel(&mut s, x, 14, [220; 3]);
            }
            for x in [191, probe] {
                for y in [21, 42] {
                    pixel(&mut s, x, y, [192, 255, 255]);
                }
            }
            pixel(&mut s, 193, 46, [186, 214, 254]);
            pixel(&mut s, probe, 46, [150, 181, 218]);
            for x in 17..29 {
                pixel(&mut s, x, 171, [160, 0, 180]);
            }
            let list = Grid(&s).camp_list(hud).unwrap();
            assert_eq!(list.column, column);
            assert_eq!(list.row(104, 52), Some(1));
            assert_eq!(list.row(104, 176), None);
            if column == ListColumn::Compendium {
                // A transition can lose the upper stats for a frame as
                // the cursor wraps from the empty password slots.
                let mut flow = PageFlow {
                    reward: true,
                    ..PageFlow::default()
                };
                let mut plan = Layout::new(&s, false, false, hud, false);
                flow.advance(&mut plan, &s, 1, hud);
                assert_eq!(plan.page, "list");
                pixel(&mut s, probe, 82, [150, 125, 228]);
                let list = Grid(&s).camp_list(Hud::default()).unwrap();
                assert_eq!(list.steps(3), 2);
            }
            let mut cursor = crate::desktop_choice::RowClick::default();
            let mut keys = Pad::empty();
            cursor.poll(Some(list), Some((104, 52)), &mut keys);
            assert_eq!(keys, Pad::DOWN);
            pixel(&mut s, 5, 10, [23, 48, 80]);
            assert!(Grid(&s).camp_list(hud).is_none());
        }
    }

    #[test]
    fn equipped_comparison_survives_the_cursor_pulse_without_confirming() {
        let mut hud = Hud::default();
        hud.stats = true;
        hud.equipment = true;
        for tint in [[72, 152, 254], [72, 153, 255], [73, 153, 255]] {
            let mut s = lcd();
            pixel(&mut s, 2, 14, tint);
            for x in [0, 53, 212] {
                pixel(&mut s, x + 15, 222, [255; 3]);
            }
            for x in [136, 143] {
                for y in [10, 31] {
                    pixel(&mut s, x, y, [141, 255, 255]);
                }
            }
            pixel(&mut s, 143, 46, [187, 218, 255]);
            let rows = Grid(&s).equipment(hud).unwrap();
            assert_eq!(rows.focus, 0);
            assert_eq!(rows.row(155, 31), Some(0));
            assert_eq!(rows.row(155, 35), None);
            assert_eq!(rows.row(155, 46), Some(1));
            assert_eq!(rows.row(155, 64), None);
            let mut click = crate::desktop_choice::RowClick::default();
            let mut pad = Pad::empty();
            click.poll(Some(rows), Some((155, 18)), &mut pad);
            assert!(pad.is_empty());
            click.poll(Some(rows), Some((155, 46)), &mut pad);
            assert_eq!(pad, Pad::DOWN);
        }
    }

    #[test]
    fn short_camp_lists_keep_the_last_row_and_full_scroll_tracks() {
        let screen = lcd();
        let mut hud = Hud::default();
        hud.stats = true;
        for column in [ListColumn::Skill, ListColumn::Expendables] {
            for focus in [0, 3] {
                let list = RowList {
                    column,
                    focus,
                    thumb: None,
                    visible: 15 ^ (1 << focus),
                };
                assert_eq!(list.sheet_height(), 100.);
                assert_eq!(
                    RowList {
                        thumb: Some(60),
                        ..list
                    }
                    .sheet_height(),
                    188.
                );
                assert_eq!(RowList { visible: 9, ..list }.sheet_height(), 188.);
                let mut page = Layout::empty("scene");
                page.camp(&Grid(&screen), list, hud);
                let (x, y) = page.touch(248., 207.).unwrap();
                assert_eq!(list.row(x, y), Some(3));
                assert_eq!(page.touch(248., 110.), None);
                assert_eq!(page.touch(248., 225.), None);
            }
        }
        for (column, visible) in [(ListColumn::MainApp, 6), (ListColumn::SubApp, 0)] {
            let mut page = Layout::empty("scene");
            page.apps(
                RowList {
                    column,
                    focus: 0,
                    thumb: None,
                    visible,
                },
                [true; 6],
            );
            assert_eq!(page.touch(382., 84.), None);
            assert!(matches!(page.touch(382., 162.), Some((86, 228..=231))));
            assert_eq!(page.parts[0].source, TOP);
        }
    }

    #[test]
    fn camp_transition_only_keeps_the_picture_until_the_next_page() {
        let screen = lcd();
        let mut flow = PageFlow::default();
        let mut menu = Layout::empty("deck");
        menu.commands = Some(CommandGrid {
            focus: 0,
            enabled: 0x7f,
        });
        flow.advance(&mut menu, &screen, 1, Hud::default());
        let mut gap = Layout::empty("list");
        gap.add(true, [0., 0., 320., 188.], 40., 11., 1.);
        flow.advance(&mut gap, &screen, 2, Hud::default());
        assert!(gap.hold_menu());
        assert!(gap.commands.is_none() && gap.touch(100., 55.).is_none());
        let mut skills = Layout::empty("list");
        let mut hud = Hud::default();
        hud.stats = true;
        let list = RowList {
            column: ListColumn::Skill,
            focus: 0,
            thumb: None,
            visible: 0,
        };
        skills.camp(&Grid(&screen), list, hud);
        flow.advance(&mut skills, &screen, 3, hud);
        assert!(!skills.hold_menu());
        assert_eq!(skills.row_list, Some(list));
        let mut gap = Layout::empty("scene");
        flow.advance(&mut gap, &screen, 4, Hud::default());
        assert!(gap.hold_menu());
        let mut later = Layout::empty("scene");
        flow.advance(&mut later, &screen, 25, Hud::default());
        assert!(!later.hold_menu());
    }

    #[test]
    fn equipment_apps_keep_the_active_row_and_only_toggle_sub_apps() {
        for (focus, column) in [(0, ListColumn::MainApp), (8, ListColumn::SubApp)] {
            let mut s = lcd();
            pixel(&mut s, 5, 10, [45, 95, 159]);
            pixel(&mut s, 244, 14, [98, 102, 109]);
            for x in [0, 53, 212, 265] {
                if x != 265 || column == ListColumn::SubApp {
                    pixel(&mut s, x + 15, 222, [255; 3]);
                }
            }
            let y = 21 + 18 * focus;
            for x in [219, 232] {
                for v in [y, y + 21] {
                    pixel(&mut s, x, v, [180, 255, 255]);
                }
            }
            for y in [52, 81, 110] {
                for x in 145..172 {
                    pixel(&mut s, x, y, [109, 239, 255]);
                }
            }
            pixel(&mut s, 232, 28 + 18 * 3, [109, 239, 255]);
            let mut hud = Hud::default();
            hud.stats = true;
            assert!(Grid(&s).title());
            assert!(Grid(&s).app_list(hud).is_none());
            hud.equipment = true;
            let page = Layout::new(&s, false, false, hud, false);
            assert_eq!(page.page, "apps");
            let list = page.row_list.unwrap();
            assert_eq!((list.focus, list.column), (focus as u8, column));
            let mut cursor = crate::desktop_choice::RowClick::default();
            let mut pad = Pad::empty();
            cursor.poll(
                Some(list),
                page.touch(365., 240. - (218 - y - 9) as f32 * 0.725),
                &mut pad,
            );
            assert_eq!(pad.contains(Pad::A), column == ListColumn::SubApp);
            assert_eq!(page.key_strip.unwrap()[5], column == ListColumn::SubApp);
            assert_eq!(list.row(80, 87), Some(3));
            assert!(list.row(80, 108).is_none());
            assert!(page.touch(301., 48.).is_none());
            assert_eq!(page.touch(378., 232.), None);
            assert_eq!(page.touch(182., 231.), None);
            assert!(matches!(page.touch(382., 84.), Some((86, 228..=231))));
        }
    }

    #[test]
    fn condition_skips_group_labels_and_keeps_help_after_enemy_scrolls_out() {
        let mut s = lcd();
        pixel(&mut s, 5, 10, [45, 95, 159]);
        pixel(&mut s, 245, 18, [98, 103, 109]);
        for x in [106, 212] {
            pixel(&mut s, x + 15, 222, [255; 3]);
        }
        for x in [211, 251] {
            for y in [39, 60] {
                pixel(&mut s, x, y, [196, 255, 255]);
            }
        }
        for i in [3, 4, 5, 6, 8] {
            pixel(&mut s, 251, 28 + 18 * i, [190, 231, 255]);
        }
        let mut hud = Hud::default();
        hud.search = true;
        let mut page = Layout::new(&s, false, false, Hud::default(), false);
        page.parts.clear();
        page.document(&Grid(&s), hud);
        assert_eq!(page.page, "condition");
        let list = page.row_list.unwrap();
        assert_eq!(list.row(75, 68), None);
        assert_eq!(list.row(75, 160), None);
        assert_eq!(list.row(75, 173), Some(8));
        assert_eq!(list.steps(8), 5);
        assert_eq!(
            RowList {
                focus: 8,
                visible: 0x7a,
                ..list
            }
            .steps(1),
            -5
        );
        assert!(matches!(
            page.touch(380., 137.),
            Some((135..=140, 228..=231))
        ));
        assert_eq!(page.touch(92., 230.), None);
        assert_eq!(page.touch(165., 230.), None);
        assert_eq!(page.touch(288., 230.), Some((116, 169)));
        let mut cursor = crate::desktop_choice::RowClick::default();
        let mut pad = Pad::empty();
        cursor.poll(Some(list), Some((70, 48)), &mut pad);
        assert!(pad.is_empty());
    }

    #[test]
    fn briefing_keeps_the_scrollbar_separate_from_the_live_command_row() {
        for n in [3, 4] {
            let mut s = lcd();
            for y in 2..9 {
                pixel(&mut s, 54, y, [72, 152, 255]);
            }
            for i in 0..n {
                for y in 110..136 {
                    for x in 11..76 {
                        pixel(
                            &mut s,
                            78 * i + x,
                            y,
                            if i == 0 { [0, 220, 255] } else { [0, 80, 255] },
                        );
                    }
                }
            }
            let mut hud = Hud::default();
            hud.mission = true;
            hud.scroll_hint = true;
            let mut plan = Layout::empty("scene");
            plan.deck(&Grid(&s), hud);
            assert_eq!(plan.page, "mission-menu");
            assert_eq!(plan.article_scroll(395., 28., 0), 1);
            assert_eq!(plan.article_scroll(395., 160., 0), -1);
            assert_eq!(plan.article_scroll(200., 210., 1), 0);
            assert!(plan.touch(200., 130.).is_none());
            let commands = plan.commands.unwrap();
            for i in 0..n {
                let x = 200. + (i as f32 + 0.5 - n as f32 * 0.5) * 78. * 1.24;
                let (u, v) = plan.touch(x, 211.).unwrap();
                assert_eq!(commands.at(u, v), Some(i as u8));
            }
        }
    }

    #[test]
    fn mission_log_keeps_the_status_column_out_of_the_row_probe() {
        let mut s = lcd();
        pixel(&mut s, 2, 14, [98, 103, 109]);
        pixel(&mut s, 5, 10, [45, 95, 159]);
        pixel(&mut s, 245, 18, [98, 103, 109]);
        for x in [0, 53, 212, 265] {
            pixel(&mut s, x + 15, 222, [255; 3]);
        }
        for x in [249, 230] {
            for y in [21, 42] {
                pixel(&mut s, x, y, [152, 255, 255]);
            }
        }
        pixel(&mut s, 230, 46, [186, 214, 253]);
        pixel(&mut s, 280, 46, [133, 163, 202]);
        let mut hud = Hud::default();
        hud.mission = true;
        hud.scroll_hint = true;
        let mut page = Layout::new(&s, false, false, Hud::default(), false);
        page.parts.clear();
        page.sheet(&Grid(&s), hud);
        assert_eq!(page.page, "mission-log");
        let list = page.row_list.unwrap();
        assert_eq!(list.row(281, 50), Some(1));
        assert_eq!(list.row(281, 68), None);
        assert_eq!(page.article_scroll(395., 104., 0), 1);
        assert_eq!(page.article_scroll(158., 104., 0), 0);
        assert_eq!(page.article_scroll(395., 183., 0), -1);
        assert_eq!(page.article_scroll(130., 115., 1), 0);
        assert_eq!(page.article_scroll(207., 115., 1), 1);
        assert_eq!(page.touch(395., 104.), None);
        assert_eq!(page.touch(139., 84.).unwrap().1, 229);
        let pick = |p: &Layout, y| p.touch(90., y).and_then(|(x, y)| list.row(x, y));
        assert_eq!(pick(&page, 101.), Some(0));
        assert_eq!(pick(&page, 117.), Some(1));
        assert_eq!(pick(&page, 133.), None);
        assert_eq!(pick(&page, 109.), None);
        assert_eq!(pick(&page, 111.), Some(1));
        assert_eq!(pick(&page, 120.), Some(1));

        // With no Extra tab the same list remains on the left. An
        // outgoing row cannot accept another click during the LCD swap.
        for x in [0, 53] {
            pixel(&mut s, x + 15, 222, [0; 3]);
        }
        page.parts.clear();
        page.sheet(&Grid(&s), hud);
        assert_eq!(page.page, "mission-log");
        assert!(page.touch(137., 83.).is_none());
        assert_eq!(pick(&page, 117.), Some(1));
        let mut flow = PageFlow::default();
        flow.advance(&mut page, &s, 1, hud);
        let mut outgoing = Layout::new(&s, false, false, Hud::default(), false);
        outgoing.page = "dossier";
        flow.advance(&mut outgoing, &s, 2, Hud::default());
        assert_eq!(outgoing.page, "mission-transition");
        assert!(outgoing.parts.iter().all(|p| !p.active));
        assert!(outgoing.hold_menu());
        outgoing.page = "deck";
        outgoing.commands = Some(CommandGrid::default());
        flow.advance(&mut outgoing, &s, 3, Hud::default());
        assert_eq!(outgoing.page, "mission-transition");
        assert!(outgoing.commands.is_none());
        let blank = lcd();
        outgoing.page = "scene";
        flow.advance(&mut outgoing, &blank, 4, Hud::default());
        assert!(outgoing.hold_menu());
        assert!(outgoing.parts.is_empty());
        assert!(outgoing.touch(80., 101.).is_none());
        for (frame, page) in [(5, "scan"), (6, "list")] {
            outgoing.page = page;
            flow.advance(&mut outgoing, &s, frame, Hud::default());
            assert!(outgoing.hold_menu());
        }
        outgoing.page = "scene";
        flow.advance(&mut outgoing, &s, 20, Hud::default());
        assert_eq!(outgoing.page, "scene");
    }
    #[test]
    fn document_index_keeps_the_new_badge_and_excludes_the_lab_list() {
        let mut s = lcd();
        pixel(&mut s, 5, 10, [45, 95, 159]);
        pixel(&mut s, 245, 18, [98, 103, 109]);
        for x in [212, 265] {
            pixel(&mut s, x + 15, 222, [255; 3]);
        }
        for x in [249, 230] {
            for y in [57, 78] {
                pixel(&mut s, x, y, [196, 255, 255]);
            }
        }
        for y in [28, 46, 82, 172] {
            pixel(&mut s, 230, y, [184, 201, 223]);
        }
        let mut hud = Hud::default();
        hud.tutorial = true;
        let page = Layout::new(&s, false, false, hud, false);
        assert_eq!(page.page, "documents");
        let list = page.row_list.unwrap();
        assert_eq!(list.focus, 2);
        assert_eq!(list.row(0, 28), Some(0));
        assert_eq!(list.row(0, 56), Some(1));
        assert_eq!(list.row(0, 58), Some(2));
        assert_eq!(list.row(127, 77), Some(2));
        assert_eq!(list.row(127, 82), Some(3));
        assert_eq!(list.row(127, 100), None);
        assert_eq!(list.row(130, 175), Some(8));
        assert_eq!(page.touch(279.5, 52.), Some((130, 175)));
        assert_eq!(page.touch(102., 38.), Some((160, 62)));
        assert_eq!(page.touch(103., 95.), None);
        assert_eq!(page.touch(210., 203.), None);
        pixel(&mut s, 68, 222, [255; 3]);
        let lab = Layout::new(&s, false, false, hud, false);
        assert_eq!(lab.page, "tutorial");
        assert!(lab.row_list.is_none() && lab.touch(305., 135.5).is_none());
    }

    #[test]
    fn battle_list_releases_its_raised_row_when_the_recipient_takes_focus() {
        let mut s = lcd();
        pixel(&mut s, 6, 14, [255, 255, 0]);
        for x in [176, 232] {
            for y in [93, 114] {
                pixel(&mut s, x, y, [152, 255, 255]);
            }
            pixel(&mut s, x, 118, [194, 232, 255]);
        }
        for x in 14..300 {
            pixel(&mut s, x, 93, [152, 255, 255]);
        }
        for y in 112..162 {
            pixel(&mut s, 312, y, [72, 152, 255]);
        }
        let plan = |lcd: &Screen| {
            let mut page = Layout::new(lcd, false, false, Hud::default(), false);
            page.parts.clear();
            page.battle(&Grid(lcd), false, [0; 2]);
            page
        };
        let list = plan(&s).row_list.unwrap();
        assert_eq!(list.row(60, 114), Some(0));
        assert_eq!(list.row(60, 115), None);
        assert_eq!(list.row(60, 118), Some(1));
        assert_eq!(list.row(60, 142), None);
        pixel(&mut s, 86, 14, [151, 253, 29]);
        assert_eq!(Grid(&s).actor(), Some(0));
        let target = plan(&s);
        assert!(target.row_list.is_none());
        assert!(target.touch(252., 195.).is_none());
    }

    #[test]
    fn demon_sources_scroll_past_no_source_and_exclude_blank_rows() {
        let mut s = lcd();
        for i in [191, 237] {
            for y in [39, 60] {
                pixel(&mut s, i, y, [114, 250, 255]);
            }
        }
        pixel(&mut s, 237, 26, [255, 255, 0]);
        pixel(&mut s, 312, 39, [72, 152, 255]);
        let list = Grid(&s).row_list(&[ListColumn::Source]).unwrap();
        assert_eq!(
            (list.column, list.focus, list.thumb),
            (ListColumn::Source, 1, Some(39))
        );
        assert_eq!(list.row(51, 33), Some(0));
        assert_eq!(list.row(51, 39), Some(1));
        assert_eq!(list.row(51, 60), Some(1));
        assert_eq!(list.row(51, 178), None);
        assert_eq!(list.row(305, 55), None);
        pixel(&mut s, 237, 26, [187, 217, 253]);
        pixel(&mut s, 237, 28, [187, 217, 253]);
        pixel(&mut s, 237, 172, [187, 217, 253]);
        let scrolled = Grid(&s).row_list(&[ListColumn::Source]).unwrap();
        assert_eq!(scrolled.row(230, 33), Some(0));
        assert_eq!(scrolled.row(155, 178), Some(8));
        assert_eq!(scrolled.row(155, 186), None);
    }

    #[test]
    fn inheritance_distinguishes_raised_rows_from_the_fixed_confirm_button() {
        for (parent, x, index) in [
            (true, 154, 0),
            (true, 154, 4),
            (true, 154, 5),
            (false, 0, 5),
        ] {
            let mut s = lcd();
            let y = 75 + 18 * index;
            for i in [20, 103] {
                for j in [y, y + 21] {
                    pixel(&mut s, x + i, j, [114, 250, 255]);
                }
            }
            pixel(&mut s, 312, 113, [72, 152, 255]);
            if !parent || index != 5 {
                pixel(&mut s, 257, 170, [255, 255, 0]);
            }
            let list = Grid(&s)
                .row_list(&[ListColumn::Parent, ListColumn::Destination])
                .unwrap();
            assert_eq!(
                (list.column == ListColumn::Parent, list.focus, list.thumb),
                (parent, index as u8, Some(113))
            );
            let mid = x as u16 + 50;
            for j in y..=y + 21 {
                assert_eq!(list.row(mid, j as u16), Some(index as u8));
            }
            assert_eq!(list.row(x as u16, y as u16), None);
            assert_eq!(list.row(153, y as u16 + 8), None);
            assert_eq!(list.row(mid, 112), None);
            assert_eq!(list.row(220, 178), parent.then_some(5));
        }
    }

    #[test]
    fn scroll_steps_wait_for_feedback_and_do_not_confirm() {
        let mut cursor = crate::desktop_choice::RowClick::default();
        let mut tick = |focus, thumb, click, mut pad| {
            cursor.poll(
                Some(RowList {
                    column: ListColumn::Parent,
                    focus,
                    thumb: Some(thumb),
                    visible: 63,
                }),
                click,
                &mut pad,
            );
            pad
        };
        let off = Pad::empty();
        assert_eq!(tick(1, 122, Some((220, 160)), off), Pad::DOWN);
        assert_eq!(tick(1, 122, None, off), Pad::DOWN);
        for _ in 0..5 {
            assert_eq!(tick(1, 122, None, off), off);
        }
        assert_eq!(tick(2, 122, None, off), Pad::DOWN);
        for _ in 0..4 {
            tick(2, 122, None, off);
        }
        assert_eq!(tick(3, 122, None, off), Pad::DOWN);
        for _ in 0..4 {
            tick(3, 122, None, off);
        }
        // The clicked skill moved to the fourth row when the list scrolled.
        assert_eq!(tick(3, 131, Some((220, 141)), off), off);
        assert_eq!(tick(3, 131, Some((220, 141)), off), Pad::A);
        assert_eq!(tick(3, 131, None, Pad::B), Pad::B);
        assert_eq!(tick(3, 131, Some((220, 178)), off), Pad::Y);
        assert_eq!(tick(3, 131, None, Pad::UP), Pad::UP);
        assert_eq!(tick(3, 131, Some((312, 82)), off), Pad::UP);
        assert_eq!(tick(3, 131, None, Pad::B), Pad::B);
        assert_eq!(tick(3, 131, None, off), off);
    }

    #[test]
    fn first_destination_has_no_invisible_second_row() {
        let mut s = lcd();
        for x in [92, 160, 229] {
            pixel(&mut s, x, 11, [23, 109, 219]);
        }
        for y in [19, 40] {
            for x in 94..=225 {
                pixel(&mut s, x, y, [174, 255, 255]);
            }
        }
        for x in [53, 212, 265] {
            pixel(&mut s, x + 15, 222, [255; 3]);
        }
        let plan = Layout::new(&s, false, false, Hud::default(), false);
        assert_eq!(plan.page, "disembark");
        let rows = plan.choices.unwrap();
        assert_eq!((rows.first, rows.focus, rows.last), (31, 31, 31));
        assert_eq!(plan.touch(64., 29.), None);
        assert_eq!(plan.touch(72., 191.), None);
        assert!(matches!(plan.touch(65., 48.), Some((155, 31))));
    }

    #[test]
    fn eight_destinations_keep_the_current_row_instead_of_three_title_slices() {
        let mut s = lcd();
        for x in [92, 160, 229] {
            pixel(&mut s, x, 11, [23, 109, 219]);
        }
        for first in (24..166).step_by(18) {
            for y in first..first + 16 {
                for x in 86..234 {
                    pixel(&mut s, x, y, [230, 234, 239]);
                }
            }
        }
        for y in 127..=148 {
            let color = if y == 127 || y == 148 {
                [174, 255, 255]
            } else {
                [0; 3]
            };
            pixel(&mut s, 224, y, color);
        }
        for x in [53, 212, 265] {
            pixel(&mut s, x + 15, 222, [255; 3]);
        }
        assert!(Grid(&s).title());
        let plan = Layout::new(&s, false, false, Hud::default(), false);
        assert_eq!(plan.page, "disembark");
        let rows = plan.choices.unwrap();
        assert_eq!((rows.first, rows.focus, rows.last), (31, 139, 157));
        assert!(matches!(
            plan.touch(69., 132.),
            Some((159..=161, 138..=139))
        ));
        assert!(matches!(
            plan.touch(66., 147.),
            Some((155..=158, 157..=158))
        ));
        assert_eq!(plan.touch(68., 213.), None);
        assert!(matches!(
            plan.touch(376., 211.),
            Some((280..=301, 220..=239))
        ));
        pixel(&mut s, 160, 11, [0; 3]);
        assert_eq!(
            Layout::new(&s, false, false, Hud::default(), false).page,
            "title"
        );
    }

    #[test]
    fn reserve_rows_follow_meters_when_portraits_change() {
        let mut lcd = lcd();
        for (x, y) in [(0, 104), (101, 104), (202, 145)] {
            for j in 5..37 {
                for i in 63..95 {
                    pixel(
                        &mut lcd,
                        x + i,
                        y + j,
                        if j % 2 == 0 {
                            [252, 252, 252]
                        } else {
                            [0, 0, 0]
                        },
                    );
                }
            }
            // The ghost of a summoned member may still have a bright name.
            for j in 22..30 {
                for i in 28..42 {
                    pixel(&mut lcd, x + i, y + j, [166, 184, 200]);
                }
            }
        }
        assert_eq!(Grid(&lcd).reserve_rows(), 0);
        for (x, y, n) in [(101, 104, 1), (202, 145, 2)] {
            for j in 26..=34 {
                for i in 27..56 {
                    let rgb = if matches!(j, 26 | 34) {
                        [0; 3]
                    } else {
                        [40, 114, 57]
                    };
                    pixel(&mut lcd, x + i, y + j, rgb);
                }
            }
            assert_eq!(Grid(&lcd).reserve_rows(), n);
        }
    }

    #[test]
    fn dimmed_member_and_empty_stock_keep_the_same_target_grid() {
        let mut s = lcd();
        pixel(&mut s, 0, 10, [45, 95, 159]);
        for y in [105, 182] {
            pixel(&mut s, 312, y, [255; 3]);
        }
        assert!(!Grid(&s).team_stock());
        pixel(&mut s, 308, 5, [0, 255, 255]);
        for stats in [true, false] {
            let mut plan = Layout::new(&s, false, false, Hud::default(), false);
            plan.parts.clear();
            let mut hud = Hud::default();
            hud.stats = stats;
            plan.sheet(&Grid(&s), hud);
            assert_eq!(plan.page, "deck");
            assert!(plan.reserve_picker);
            assert!(matches!(plan.touch(375., 155.), Some((160..=239, 12..=95))));
            assert!(matches!(
                plan.touch(241., 185.),
                Some((145..=160, 140..=180))
            ));
            assert_eq!(plan.touch(181., 137.), None);
        }
    }

    #[test]
    fn battle_stock_leaves_the_target_stats_and_last_skill_clear() {
        let mut s = lcd();
        for x in 160..240 {
            pixel(&mut s, x, 17, [40, 74, 140]);
        }
        for x in [0, 53, 212, 265] {
            pixel(&mut s, x + 15, 222, [230; 3]);
        }
        for style in [Style::Immersive, Style::Navigation, Style::Visor] {
            let mut plan = Layout::new(&s, false, false, Hud::default(), false);
            plan.parts.clear();
            plan.reserves(&Grid(&s), style, true);
            assert!(plan.reserve_picker);
            assert!(plan
                .parts
                .iter()
                .all(|p| !p.lower || p.source[1] + p.source[3] <= 218.));
            if style != Style::Immersive {
                assert_eq!(plan.touch(92., 145.), None);
                assert_eq!(plan.touch(244., 135.), None);
                continue;
            }
            for x in [31., 86., 200., 264., 321.] {
                assert_eq!(plan.touch(x, 228.), None);
            }
            assert_eq!(plan.touch(92., 202.), None);
            assert_eq!(plan.touch(276., 134.), None);
            assert!(matches!(plan.touch(366., 40.), Some((0..=79, 47..=49))));
            assert!(matches!(plan.touch(366., 120.), Some((80..=159, 47..=49))));
            assert!(matches!(plan.touch(366., 200.), Some((240..=319, 47..=49))));
            assert!(matches!(plan.touch(171., 183.), Some((48..=50, 158..=160))));
            assert_eq!(plan.key_strip, Some([true, true, false, false, true, true]));
        }
    }

    #[test]
    fn change_keeps_empty_positions_clickable_without_an_upper_status_sheet() {
        let mut s = lcd();
        for x in 240..320 {
            pixel(&mut s, x, 17, [40, 74, 140]);
        }
        for y in [105, 182] {
            pixel(&mut s, 312, y, [255; 3]);
        }
        for y in [14, 93] {
            pixel(&mut s, 2, y, [255, 255, 0]);
        }
        pixel(&mut s, 2, 2, [32, 74, 160]);
        for x in 12..70 {
            for y in 26..50 {
                pixel(&mut s, x, y, [190; 3]);
            }
        }
        pixel(&mut s, 5, 80, [24, 39, 60]);
        let mut sheet = None;
        for (focus, x, y) in [(2, 160, 14), (3, 240, 14), (8, 102, 144)] {
            let mut cursor = s.clone();
            for u in x + 8..x + 72 {
                pixel(&mut cursor, u, y, [151, 253, 29]);
            }
            let mut hud = Hud::default();
            hud.stats = focus == 2;
            let plan = Layout::new(&cursor, false, false, hud, false);
            assert!(plan.reserve_picker, "focus {focus}: {}", plan.page);
            let grid = plan.reserve_grid.unwrap();
            assert_eq!(grid.focus, focus);
            let (u, v) = plan.touch(370., 210.).unwrap();
            assert_eq!(grid.cell(u, v), Some(3));
            let dest = plan.parts.iter().find(|p| !p.lower).unwrap().dest;
            assert_eq!(*sheet.get_or_insert(dest), dest);
        }
        // A revival item cannot summon a demon into a vacant position.
        pixel(&mut s, 5, 80, [0; 3]);
        assert_eq!(Grid(&s).reserve_party(true), 0b0111);
    }

    #[test]
    fn battle_reserves_keep_the_party_and_stock_on_screen_at_each_size() {
        for count in 1..=4 {
            let mut s = lcd();
            for x in count * 80..320 {
                pixel(&mut s, x, 17, [40, 74, 140]);
            }
            let mut plan = Layout::new(&s, false, false, Hud::default(), false);
            plan.parts.clear();
            plan.reserves(&Grid(&s), Style::Immersive, true);
            let cells: Vec<_> = plan.parts.iter().filter(|p| p.active).collect();
            assert_eq!(cells.len(), count + 1);
            for (i, p) in cells.iter().enumerate() {
                let [x, y, w, h] = p.dest;
                assert!(x >= 0. && y >= 0. && x + w <= 400.001 && y + h <= 240.001);
                let (u, v) = plan.touch(x + w / 2., y + h / 2.).unwrap();
                if i < count {
                    assert_eq!(u as usize / 80, i);
                    assert!(v < 96);
                    if count >= 3 {
                        assert!((y - 240. * i as f32 / count as f32).abs() < 0.001);
                        assert!((x + w - 400.).abs() < 0.001);
                    }
                } else {
                    assert!((96..188).contains(&v));
                    assert!(
                        (y + h - plan.parts.iter().find(|p| !p.lower).unwrap().dest[3]).abs()
                            < 0.001
                            || count == 1
                    );
                }
            }
        }
    }

    #[test]
    fn last_raised_skill_keeps_the_review_and_its_buttons_in_place() {
        let mut data = lcd();
        for x in [0, 53, 212, 265] {
            pixel(&mut data, x + 15, 222, [230; 3]);
        }
        let mut hud = Hud::default();
        hud.skill_panel = true;
        hud.stats = true;
        let mut last = None;
        for y in [131, 133, 134, 135] {
            pixel(&mut data, 8, y, [182, 244, 255]);
            let mut plan = Layout::new(&data, false, false, hud, false);
            plan.parts.clear();
            plan.sheet(&Grid(&data), hud);
            assert_eq!(plan.page, "list");
            let fuse = plan.touch(384., 197.);
            assert!(matches!(fuse, Some((267..=316, 220..=239))));
            if last.is_some() {
                assert_eq!(last, fuse);
            }
            last = fuse;
            assert_eq!(plan.touch(382., 205.), None);
        }
    }

    fn next_strip(data: &mut Screen) {
        for dx in [159, 212, 265] {
            for x in 16..45 {
                for y in 222..234 {
                    let white = dx == 212 || (dx == 265 && y >= 225);
                    pixel(data, dx + x, y, [if white { 255 } else { 0 }; 3]);
                }
            }
        }
    }

    #[test]
    fn notice_owns_the_battle_grid_until_next_retires() {
        let mut data = lcd();
        for y in 105..144 {
            for x in 6..77 {
                pixel(&mut data, x, y, [255; 3]);
            }
        }
        let show = |screen: &Screen, dialogue| {
            let mut plan = Layout::new(screen, false, false, Hud::default(), false);
            plan.parts.clear();
            plan.battle(&Grid(screen), dialogue, [0; 2]);
            plan
        };
        let entering = show(&data, true);
        assert_eq!(entering.page, "message");
        assert_eq!(entering.parts.len(), 1);
        let normal = show(&data, false);
        assert_eq!(normal.page, "battle");
        assert_eq!(normal.touch(370., 230.), None);
        assert!(normal.touch(217., 200.).is_some());
        next_strip(&mut data);
        let live = show(&data, true);
        assert_eq!(live.page, "message");
        assert_eq!(live.touch(370., 230.), Some((290, 230)));
        assert_eq!(live.touch(223., 193.), None);
        let leaving = show(&data, false);
        assert_eq!(leaving.page, "message");
        assert_eq!(leaving.touch(370., 230.), None);
        assert!(leaving.key_strip.is_none());
    }

    #[test]
    fn fusion_warning_covers_the_grid_and_only_next_remains_live() {
        let mut data = lcd();
        let mut hud = Hud::default();
        hud.dialogue = true;
        next_strip(&mut data);
        let mut plan = Layout::new(&data, false, false, hud, false);
        plan.parts.clear();
        plan.parents(&Grid(&data), hud);
        assert_eq!(plan.page, "message");
        assert_eq!(plan.touch(328., 186.), None);
        assert_eq!(plan.touch(381., 198.), None);
        assert_eq!(plan.touch(370., 230.), Some((290, 230)));
        assert_eq!(plan.key_strip, Some(NEXT_ONLY));
    }

    #[test]
    fn source_keeps_both_help_lines_and_the_last_stock_row() {
        let mut data = lcd();
        for x in [2, 154, 301] {
            pixel(&mut data, x, 16, [99, 109, 123]);
        }
        pixel(&mut data, 8, 185, [160, 188, 255]);
        let mut hud = Hud::default();
        hud.style = Style::Immersive;
        pixel(&mut data, 68, 222, [255; 3]);
        let mut plan = Layout::new(&data, false, false, hud, false);
        plan.parts.clear();
        plan.parents(&Grid(&data), hud);
        let note = plan
            .parts
            .iter()
            .find(|p| p.source == [0., 188., 320., 30.])
            .unwrap();
        assert_eq!(note.dest, [40., 210., 320., 30.]);
        assert!(!plan.parts.iter().any(|p| !p.lower && p.source[1] == 202.));
        assert_eq!(plan.touch(260., 221.), None);
        assert_eq!(plan.touch(381., 199.), None);
        assert!(matches!(plan.touch(118., 40.), Some((69..=103, 224..=235))));
        assert!(matches!(
            plan.touch(226., 205.),
            Some((309..=316, 180..=185))
        ));
    }

    #[test]
    fn inheritance_keeps_both_columns_and_reset_above_the_description() {
        let screen = lcd();
        let mut plan = Layout::new(&screen, false, false, Hud::default(), false);
        plan.inheritance([false, false, true, true, true, true]);
        let point = |x, y| plan.touch(x, y);
        assert!(matches!(point(218., 165.), Some((0..=151, 110..=132))));
        assert!(matches!(point(309., 147.), Some((154..=305, 93..=114))));
        assert!(matches!(point(352., 200.), Some((154..=305, 165..=186))));
        assert_eq!(point(351., 101.), Some((168, 230))); // X
        assert_eq!(point(375., 101.), Some((192, 230))); // RESET
        assert_eq!(point(392., 101.), Some((209, 230)));
        assert_eq!(point(275., 219.), None);
        assert_eq!(point(368., 226.), None);
    }

    #[test]
    fn empty_files_keep_the_scroll_bar_and_live_buttons() {
        let mut data = lcd();
        pixel(&mut data, 0, 10, [45, 95, 159]);
        pixel(&mut data, 289, 18, [0, 255, 255]);
        pixel(&mut data, 312, 28, [255; 3]);
        assert!(!Grid(&data).file());
        pixel(&mut data, 312, 182, [255; 3]);
        pixel(&mut data, 3, 158, [37, 100, 101]);
        for x in [159, 212, 265] {
            pixel(&mut data, x + 15, 222, [245; 3]);
            for y in [226, 227, 233, 234] {
                for i in 18..48 {
                    pixel(&mut data, x + i, y, [255; 3]);
                }
            }
        }
        for x in [212, 265] {
            pixel(&mut data, x + 22, 226, [30; 3]);
        }
        let hud = Hud::default();
        let mut plan = Layout::new(&data, false, false, hud, false);
        assert!(Grid(&data).file());
        plan.parts.clear();
        plan.files();
        PageFlow::default().advance(&mut plan, &data, 1, hud);
        let list = plan.file_list.unwrap();
        assert!(list.scroll);
        assert_eq!(list.focus, Some(2));
        assert_eq!(list.keys, [false, true, true]);
        assert_eq!(plan.touch(344., 186.), Some((304, 186)));
        assert_eq!(plan.touch(352., 182.), Some((312, 182)));
        assert_eq!(plan.touch(333., 229.), Some((293, 229)));
        assert_eq!(plan.touch(360., 229.), None);
    }

    #[test]
    fn load_tracks_the_lit_badge_above_and_below_the_field_save() {
        let mut data = lcd();
        pixel(&mut data, 0, 10, [45, 95, 159]);
        pixel(&mut data, 19, 18, FIELD_SAVE);
        assert!(Grid(&data).file());
        assert_eq!(Grid(&data).selected_file(), Some(14));
        pixel(&mut data, 19, 18, [86, 53, 0]);
        for y in [72, 130] {
            pixel(&mut data, 19, y + 4, [72, 152, 255]);
            assert!(Grid(&data).file());
            assert_eq!(Grid(&data).selected_file(), Some(y));
            pixel(&mut data, 19, y + 4, [36, 76, 128]);
        }
        pixel(&mut data, 0, 10, [23, 48, 80]);
        assert!(!Grid(&data).file());
    }

    #[test]
    fn select_ring_owns_both_arcs_and_the_overlap() {
        for focus in [83, 103] {
            let rows = ChoiceRows {
                first: 83,
                focus,
                last: 103,
            };
            let mut s = lcd();
            let data = Arc::make_mut(&mut s.0);
            for y in 64..122 {
                for x in 0..144 {
                    let alpha = if rows.on_ring(x as f32, y as f32) {
                        255
                    } else {
                        185
                    };
                    data[(y * 320 + x) * 4 + 3] = alpha;
                }
            }
            let mut plan = Layout::new(&s, false, false, Hud::default(), false);
            plan.parts.clear();
            plan.add(true, [0., 64., 144., 58.], 236., 67., 1.);
            plan.choices = Some(rows);
            plan.painted = Some(s);
            let at = |x: i32, dy: i32| {
                let (_, y) = plan.touch((236 + x) as f32, (3 + focus + dy) as f32)?;
                rows.row(y)
            };
            for dy in -18..=18 {
                assert_eq!(at(22, dy), Some(focus));
            }
            let (dy, next) = if focus == 83 { (13, 103) } else { (-13, 83) };
            assert_eq!(at(42, dy), Some(next));
            assert_eq!(at(70, dy), Some(next));
        }
    }

    #[test]
    fn overwrite_keeps_only_the_recent_field_save_header_and_blocks_its_hits() {
        let mut source = lcd();
        pixel(&mut source, 19, 76, FIELD_SAVE);
        pixel(&mut source, 121, 79, [150, 180, 250]);
        let mut hud = Hud::default();
        hud.mission = true;
        let mut flow = PageFlow::default();
        let mut files = Layout::new(&source, false, false, hud, false);
        files.page = "files";
        flow.advance(&mut files, &source, 20, hud);
        hud.dialogue = true;
        let mut fading = source.clone();
        pixel(&mut fading, 19, 76, [193, 153, 88]);
        pixel(&mut fading, 5, 72, [144, 255, 255]);
        pixel(&mut fading, 5, 73, [138, 201, 242]);
        files.add(true, LOWER, 40., 0., 1.);
        flow.advance(&mut files, &fading, 24, hud);
        assert_eq!(files.touch(80., 100.), None);
        files.page = "deck";
        files.commands = Some(CommandGrid {
            focus: 0,
            enabled: 1,
        });
        flow.advance(&mut files, &fading, 26, hud);
        assert_eq!(files.page, "files");
        assert!(files.commands.is_none());
        assert_eq!(files.touch(80., 100.), None);
        let bottom = lcd();
        for (tick, visible) in [(33, true), (50, true), (80, false)] {
            let mut modal = Layout::new(&bottom, false, false, hud, false);
            modal.page = "choice";
            modal.choices = Some(ChoiceRows {
                first: 83,
                focus: 103,
                last: 103,
            });
            modal.add(true, [0., 64., 144., 58.], 6., 93., 1.);
            let mut layer = bottom.clone();
            for y in [83, 103] {
                Arc::make_mut(&mut layer.0)[(y * 320 + 64) * 4 + 3] = 255;
            }
            modal.painted = Some(layer);
            flow.advance(&mut modal, &bottom, tick, hud);
            assert_eq!(modal.page == "file-confirm", visible);
            assert_eq!(
                Grid(modal.surface(&bottom)).rgb(121, 7) == [150, 180, 250],
                visible
            );
            assert_eq!(modal.touch(152., 55.), None);
            assert_eq!(modal.touch(205., 23.), None);
            if visible {
                assert_eq!(modal.touch(70., 112.), None);
                assert_eq!(modal.touch(300., 86.), Some((64, 83)));
                assert_eq!(modal.touch(300., 106.), Some((64, 103)));
                assert_eq!(modal.parts.last().unwrap().dest, [96., 16., 298., 14.]);
            }
        }
    }
}
