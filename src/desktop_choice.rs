//! Not all Redux touchscreen widgets accept a stylus. Paper lists require
//! directional input. Wait for a visible change after each step; never
//! confirm after a move, including when a guest skips a disabled entry.
use crate::view::{ChoiceRows, CommandGrid, FileList, ListColumn, RowList, NEXT_ONLY};
use zakuro_core::services::hid::{InputState, PadState as Pad};

mod partners;
mod reserve;
mod targets;
pub use partners::PartnerClick;
pub use reserve::ReserveClick;
pub use targets::TargetClick;

// On a dialogue choice the guest can sample every other refresh. Keep a
// short keyboard or gamepad tap through the next poll only while the
// same answer still has focus. A pointer click already has its own pulse.
#[derive(Default)]
pub struct AnswerTap(Option<(i32, i32, i32)>);
impl AnswerTap {
    pub fn poll(&mut self, rows: Option<ChoiceRows>, pressed: bool, buttons: &mut Pad) {
        let current = rows.map(|r| (r.first, r.last, r.focus));
        let last = self.0.take();
        if pressed && *buttons == Pad::A {
            self.0 = current;
        } else if last.is_some() && last == current && buttons.is_empty() {
            buttons.insert(Pad::A);
        }
    }
}

// Field map input is sampled every other refresh. Keep a short tap for
// one extra poll on the same map, without extending a drag or a HUD key.
#[derive(Default)]
pub struct MapTap(Option<(&'static str, (u16, u16))>);
impl MapTap {
    pub fn poll(
        &mut self,
        page: Option<&'static str>,
        press: bool,
        touch: &mut Option<(u16, u16)>,
    ) {
        let prior = self.0.take();
        let Some(page @ ("field" | "map" | "legend" | "map-select")) = page else {
            return;
        };
        if press {
            self.0 = touch.filter(|&(_, y)| y < 218).map(|xy| (page, xy));
        } else if touch.is_none() {
            *touch = prior.filter(|&(p, _)| p == page).map(|(_, xy)| xy);
        }
    }
}

// BACK appears while a floor change is still sliding. After RE, STEP
// returns before the guest actually accepts a turn on the player's floor.
#[derive(Default)]
pub struct MapReturn {
    panned: bool,
    stroke: Option<(u16, u16)>,
    back_ticks: u8,
    turning_right: Option<bool>,
    pending: Option<Recenter>,
}
#[derive(Default)]
struct Recenter {
    panned: bool,
    age: u8,
    sent: bool,
    home_ticks: u8,
    turn: Option<(Pad, f32)>,
}
impl MapReturn {
    pub fn recentering(&self) -> bool {
        // The floor label and STEP return several frames before the tiles.
        self.pending.as_ref().is_some_and(|h| h.panned || h.sent)
    }

    // On the current floor the STEP labels stay lit even if the player
    // marker has scrolled out of view. Remember drags until we close.
    pub fn track_map(&mut self, touch: Option<(u16, u16)>) {
        self.stroke = touch.filter(|&(x, y)| (32..=284).contains(&x) && (20..=203).contains(&y));
        if self.stroke.is_some() {
            self.panned = true;
        } else if matches!(touch, Some((290..=319, 104..=131))) {
            self.panned = false;
        }
    }

    pub fn poll(
        &mut self,
        closing: bool,
        back: bool,
        active: bool,
        input: &mut InputState,
    ) -> bool {
        self.back_ticks = if back {
            self.back_ticks.saturating_add(1)
        } else {
            0
        };
        // Only a fresh turn belongs to the field. A direction already
        // held in the map must not be replayed after the player lets go.
        let right = match input.buttons {
            Pad::LEFT | Pad::RIGHT if input.circle_x == 0. => Some(input.buttons == Pad::RIGHT),
            pad if pad.is_empty() && input.circle_x.abs() > 0.5 => Some(input.circle_x > 0.),
            _ => None,
        };
        let previous = std::mem::replace(&mut self.turning_right, right);
        if closing {
            self.pending = Some(Recenter {
                panned: std::mem::take(&mut self.panned),
                ..Default::default()
            });
        }
        let Some(mut home) = self.pending.take() else {
            return false;
        };
        // Never queue a step, a diagonal or a confirmation. Another
        // action, a lost window or a new sheet cancels the buffered turn.
        let idle = input.buttons.is_empty() && input.circle_x == 0.;
        if !active
            || input.touch.is_some()
            || input.circle_y != 0.
            || (right.is_none() && !idle)
            || home.age >= 60
        {
            return false;
        }
        home.age += 1;
        let pan = home.panned && !home.sent;
        if back || pan {
            if home.home_ticks > 10 {
                return false;
            }
            home.home_ticks = 0;
        } else if !home.sent && !idle {
            // Closing a centered map leaves ordinary steering untouched.
            return false;
        } else if home.sent {
            home.home_ticks += 1;
            // The old grid remains for five more guest updates. Hold a
            // released key across one input sample, then forget it.
            if home.home_ticks > 10 {
                if let Some((key, x)) = home.turn.filter(|_| idle) {
                    input.buttons = key;
                    input.circle_x = x;
                    if home.home_ticks == 11 {
                        self.pending = Some(home);
                    }
                }
                return false;
            }
        }
        if right.is_some() {
            if right != previous {
                home.turn = Some((input.buttons, input.circle_x));
            }
            input.buttons = Pad::empty();
            input.circle_x = 0.;
        }
        // Don't join the recenter tap to the preceding stylus drag.
        if pan && home.age <= 4 {
            input.touch = self.stroke;
        }
        let recenter = !closing
            && !home.sent
            && if pan {
                home.age >= 9 && (!back || self.back_ticks > 8)
            } else {
                self.back_ticks > 8
            };
        home.sent |= recenter;
        self.pending = Some(home);
        recenter
    }
}

// The tutorial strip displays pad legends. The game ignores stylus taps
// on them. Hide must remain held while the page itself is invisible.
#[derive(Default)]
pub struct LessonClick {
    tap: Option<Pad>,
    hide: bool,
}
impl LessonClick {
    pub fn scroll(&mut self, direction: i32) {
        self.hide = false;
        self.tap = Some(Pad::Y | if direction > 0 { Pad::UP } else { Pad::DOWN });
    }
    pub fn press(&mut self, touch: Option<(u16, u16)>) {
        *self = Self::default();
        let Some((x, 220..=239)) = touch else { return };
        match x {
            53..=104 => self.hide = true,
            213..=264 => self.tap = Some(Pad::B),
            266..=317 => self.tap = Some(Pad::A),
            _ => (),
        }
    }
    pub fn poll(
        &mut self,
        visible: bool,
        scrollable: bool,
        down: bool,
        edge: bool,
        buttons: &mut Pad,
    ) {
        if !buttons.is_empty() {
            *self = Self::default();
        } else if self.hide {
            self.hide = down;
            if down || edge {
                buttons.insert(Pad::R);
            }
        } else if let Some(button) = self.tap.take() {
            if visible && (!button.contains(Pad::Y) || scrollable) {
                buttons.insert(button);
                if edge {
                    self.tap = Some(button);
                }
            }
        }
    }
}

// The lower strip shows gamepad legends. Keep one short press on the
// same strip, cancelling it if Next or the confirmation takes over.
#[derive(Default)]
pub struct StripClick {
    held: Option<([bool; 6], Pad)>,
    next_delay: u8,
}
impl StripClick {
    const KEYS: [Pad; 6] = [Pad::L, Pad::R, Pad::Y, Pad::X, Pad::B, Pad::A];

    pub fn hit((x, y): (u16, u16)) -> Option<Pad> {
        if !(220..240).contains(&y) || !(2..=51).contains(&(x % 53)) {
            return None;
        }
        Self::KEYS.get(usize::from(x / 53)).copied()
    }

    pub fn poll(&mut self, keys: Option<[bool; 6]>, press: Option<Pad>, buttons: &mut Pad) {
        let held = self.held.take();
        if keys != Some(NEXT_ONLY) {
            self.next_delay = 0;
        } else if buttons.contains(Pad::A) {
            self.next_delay = 6;
        }
        let Some(keys) = keys.filter(|_| buttons.is_empty()) else {
            return;
        };
        if let Some((_, key)) = held.filter(|(k, _)| *k == keys) {
            buttons.insert(key);
        } else if self.next_delay != 0 {
            self.next_delay -= 1;
        } else if let Some(key) = press {
            if Self::KEYS
                .into_iter()
                .zip(keys)
                .any(|(k, active)| active && k == key)
            {
                buttons.insert(key);
                self.held = Some((keys, key));
                // The first battle command can already consume a second
                // click six polls before the notice leaves the display.
                if keys == NEXT_ONLY {
                    self.next_delay = 6;
                }
            }
        }
    }
}

// Redux ignores the stylus in the file browser. A click moves to a
// visible slot or presses a key, never both. For a two-row move wait for
// the middle row to light up instead of guessing when the list responds.
#[derive(Default)]
pub struct FileClick {
    second_poll: Option<Pad>,
    delay: u8,
    target: Option<(u16, bool, u8)>,
}
impl FileClick {
    fn tap(&mut self, key: Pad, buttons: &mut Pad) {
        buttons.insert(key);
        self.second_poll = Some(key);
        // Input is sampled every other tick. The new file can take eight
        // ticks to reach the LCD. Ignore early Confirm and Delete presses.
        self.delay = 8;
    }
    pub fn poll(&mut self, list: Option<FileList>, click: Option<(u16, u16)>, buttons: &mut Pad) {
        let Some(list) = list.filter(|_| buttons.is_empty()) else {
            *self = Self::default();
            return;
        };
        if let Some(key) = self.second_poll.take() {
            buttons.insert(key);
            return;
        }
        if matches!(click, Some((214..=263, 220..=239))) && list.keys[1] {
            self.target = None;
            self.tap(Pad::B, buttons);
            return;
        }
        if let Some((3..=304, y @ 14..=186)) = click {
            if list.scroll && (y - 14) % 58 < 57 {
                self.target = Some(((y - 14) / 58, false, 24));
            }
        }
        if self.delay > 0 {
            self.delay -= 1;
            return;
        }
        if let Some((slot, stepped, remaining)) = self.target.take() {
            // Empty slots have a blinking border and no permanent badge.
            if remaining == 0 || !list.scroll || list.focus == Some(slot) {
                return;
            }
            self.target = Some((slot, stepped, remaining - 1));
            if let Some(from) = list.focus {
                if !stepped || from == 1 {
                    self.target = (from.abs_diff(slot) == 2).then_some((slot, true, 24));
                    self.tap(if from < slot { Pad::DOWN } else { Pad::UP }, buttons);
                }
            }
            return;
        }
        match click {
            Some((307..=316, 26..=31)) if list.scroll => self.tap(Pad::UP, buttons),
            Some((307..=316, 180..=185)) if list.scroll => self.tap(Pad::DOWN, buttons),
            Some((161..=210, 220..=239)) if list.keys[0] && list.focus.is_some() => {
                self.tap(Pad::X, buttons)
            }
            Some((267..=316, 220..=239)) if list.keys[2] && list.focus.is_some() => {
                self.tap(Pad::A, buttons)
            }
            _ => (),
        }
    }
}

// These lists can scroll under a stationary cursor. Count the requested
// steps once, then wait for each move to show up before sending another.
// Only a separate click on the focused row can confirm it.
#[derive(Default)]
pub struct RowClick {
    repeat: Option<(RowList, Pad)>,
    movement: Option<(RowList, i8, u8)>,
}

impl RowClick {
    pub fn moving(&self) -> bool {
        self.movement.is_some()
    }

    pub fn poll(&mut self, list: Option<RowList>, click: Option<(u16, u16)>, buttons: &mut Pad) {
        let Some(list) = list.filter(|_| buttons.is_empty()) else {
            *self = Self::default();
            return;
        };
        if let Some((old, key)) = self.repeat.take() {
            if old == list {
                buttons.insert(key);
            }
            return;
        }
        let steps = if let Some((old, left, wait)) = self.movement.take() {
            if old.column != list.column || wait == 0 {
                return;
            }
            if wait >= 22 || (old.focus == list.focus && old.thumb == list.thumb) {
                self.movement = Some((old, left, wait - 1));
                return;
            }
            left
        } else if let Some((x, y)) = click {
            if list.column != ListColumn::Destination
                && (307..=316).contains(&x)
                && list.thumb.is_some()
            {
                match y {
                    44..=49 if list.column == ListColumn::Gear => -1,
                    26..=31 if list.column.full_height() && list.column != ListColumn::Gear => -1,
                    80..=85 if list.column == ListColumn::Parent => -1,
                    104..=109 if list.column == ListColumn::Battle => -1,
                    178..=183 if list.column == ListColumn::Battle => 1,
                    180..=185 if list.column != ListColumn::Battle => 1,
                    _ => return,
                }
            } else {
                let Some(row) = list.row(x, y) else {
                    return;
                };
                if list.column == ListColumn::Parent && row == 5 {
                    self.repeat = Some((list, Pad::Y));
                    buttons.insert(Pad::Y);
                    return;
                }
                if row == list.focus && row == 0 && list.column == ListColumn::Gear {
                    return;
                }
                if row == list.focus
                    && !matches!(list.column, ListColumn::Condition | ListColumn::MainApp)
                {
                    self.repeat = Some((list, Pad::A));
                    buttons.insert(Pad::A);
                    return;
                }
                list.steps(row)
            }
        } else {
            return;
        };
        if steps != 0 {
            let key = if steps < 0 { Pad::UP } else { Pad::DOWN };
            buttons.insert(key);
            self.repeat = Some((list, key));
            self.movement = Some((list, steps - steps.signum(), 24));
        }
    }
}

#[derive(Default)]
pub struct Selection {
    target: Option<(ChoiceRows, i32)>,
    pulse: Option<(Pad, u8)>,
    wait: u8,
}

#[derive(Default)]
pub struct CommandClick {
    pending: Option<(CommandGrid, u8)>,
    ticks: u8,
    pulse: Option<(u8, Pad, u8)>,
}
impl CommandClick {
    pub fn click(&mut self, grid: CommandGrid, cell: u8) {
        if self.pending.is_some() || self.pulse.is_some() {
            return;
        }
        self.ticks = 0;
        if cell == grid.focus {
            self.pulse = Some((grid.enabled, Pad::A, 6));
        } else {
            self.pending = Some((grid, cell));
        }
    }
    pub fn poll(&mut self, grid: Option<CommandGrid>, buttons: &mut Pad) {
        if grid.is_none() || !buttons.is_empty() {
            *self = Self::default();
        } else if let Some((enabled, pad, len)) = self.pulse {
            // The guest samples every other refresh. Leave two neutral
            // ticks or two moves in the same direction can merge.
            if grid.is_none_or(|g| g.enabled != enabled) {
                *self = Self::default();
                return;
            }
            if len == 0 {
                self.pulse = None;
            } else {
                if len > 1 {
                    buttons.insert(pad);
                }
                self.pulse = Some((enabled, pad, len - 1));
            }
            self.ticks += 1;
        } else if let (Some((prev, cell)), Some(grid)) = (self.pending, grid) {
            // A second click is required to confirm. Moving across a short
            // row must never activate a newly opened submenu.
            if self.ticks > 32 || grid.enabled != prev.enabled || grid.focus == cell {
                *self = Self::default();
                return;
            }
            if self.ticks == 0 || (prev.focus != grid.focus && self.ticks > 3) {
                let (from, to) = (grid.focus, cell);
                let button = if from / 4 != to / 4
                    && (from < 4 && grid.enabled & (1 << (4 + from)) != 0 || from >= 4)
                {
                    if from < 4 {
                        Pad::DOWN
                    } else {
                        Pad::UP
                    }
                } else if to % 4 > from % 4 {
                    Pad::RIGHT
                } else {
                    Pad::LEFT
                };
                self.pending = Some((grid, cell));
                buttons.insert(button);
                self.pulse = Some((grid.enabled, button, 5));
            }
            self.ticks += 1;
        }
    }
}

impl Selection {
    pub fn moving(&self) -> bool {
        self.target.is_some()
    }
    pub fn destination(&mut self, rows: ChoiceRows, x: u16, y: u16) {
        // The highlighted FIELD row grows over both neighbours. Test it
        // first, following the bevels and the two-pixel gaps between rows.
        let hit = |top: i32, h: i32, left: i32| {
            let j = i32::from(y) - top;
            (0..h).contains(&j)
                && (left + (8 - j).max(0)..320 - left - (j + 9 - h).max(0)).contains(&i32::from(x))
        };
        let target = if hit(rows.focus - 12, 22, 83) {
            (!self.moving()).then_some(rows.focus)
        } else {
            (rows.first..=rows.last)
                .step_by(18)
                .find(|&row| row != rows.focus && hit(row - 7, 16, 86))
        };
        self.point(rows, target);
    }
    pub fn click(&mut self, rows: ChoiceRows, y: u16) {
        self.point(rows, rows.row(y));
    }
    fn point(&mut self, rows: ChoiceRows, target: Option<i32>) {
        *self = Self::default();
        if let Some(target) = target {
            if rows.focus == target {
                self.pulse = Some((Pad::A, 5));
            } else {
                self.target = Some((rows, target));
            }
        }
    }
    pub fn poll(&mut self, rows: Option<ChoiceRows>, buttons: &mut Pad) {
        if rows.is_none() || !buttons.is_empty() {
            *self = Self::default();
            return;
        }
        if let Some((button, ticks)) = self.pulse {
            buttons.insert(button);
            self.pulse = (ticks > 1).then_some((button, ticks - 1));
        } else if let (Some((prev, target)), Some(current)) = (self.target, rows) {
            let past = (target - prev.focus).signum() != (target - current.focus).signum();
            if prev.first != current.first || prev.last != current.last || past || self.wait >= 36 {
                *self = Self::default();
            } else if self.wait == 0 || (current.focus != prev.focus && self.wait >= 4) {
                let button = if current.focus < target {
                    Pad::DOWN
                } else {
                    Pad::UP
                };
                self.target = Some((current, target));
                self.wait = 1;
                buttons.insert(button);
                self.pulse = Some((button, 4));
            } else {
                self.wait += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_next_click_does_not_open_skill() {
        let mut strip = StripClick::default();
        let mut tick = |click: bool, mut buttons| {
            strip.poll(Some(NEXT_ONLY), click.then_some(Pad::A), &mut buttons);
            buttons
        };
        let off = Pad::empty();
        assert_eq!(tick(true, off), Pad::A);
        assert_eq!(tick(false, off), Pad::A);
        for _ in 0..6 {
            assert_eq!(tick(true, off), off);
        }
        assert_eq!(tick(true, off), Pad::A);
        assert_eq!(tick(false, Pad::B), Pad::B);
        assert_eq!(tick(false, Pad::A), Pad::A);
        assert_eq!(tick(true, off), off);
    }

    #[test]
    fn fusion_strip_respects_dashes_margins_and_the_warning() {
        let inherit = Some([false, false, true, true, true, true]);
        let next = Some([false, false, false, false, false, true]);
        let mut click = StripClick::default();
        let mut poll = |strip, hit: Option<(u16, u16)>, mut buttons| {
            click.poll(strip, hit.and_then(StripClick::hit), &mut buttons);
            buttons
        };
        let off = Pad::empty();
        for x in [
            2, 26, 55, 105, 106, 107, 158, 159, 160, 211, 213, 264, 266, 317, 319,
        ] {
            assert_eq!(poll(inherit, Some((x, 226)), off), off);
        }
        assert_eq!(poll(inherit, Some((110, 219)), off), off);
        assert_eq!(poll(inherit, Some((110, 223)), off), Pad::Y);
        assert_eq!(poll(next, None, off), off);
        assert_eq!(poll(next, Some((182, 227)), off), off);
        assert_eq!(poll(next, Some((303, 229)), off), Pad::A);
        assert_eq!(poll(next, None, off), Pad::A);
        assert_eq!(poll(next, None, off), off);
        assert_eq!(poll(inherit, Some((160 + 20, 222)), off), Pad::X);
        assert_eq!(poll(inherit, None, Pad::B), Pad::B);
        assert_eq!(poll(inherit, None, off), off);
    }

    #[test]
    fn file_click_needs_visible_progress_and_a_separate_action() {
        let mut picker = FileClick::default();
        let mut tick = |focus, hit| {
            let mut buttons = Pad::empty();
            picker.poll(
                Some(FileList {
                    focus,
                    scroll: true,
                    keys: [true; 3],
                }),
                hit,
                &mut buttons,
            );
            buttons
        };
        let confirm = Some((294, 229));
        let none = Pad::empty();
        assert_eq!(tick(Some(0), Some((304, 186))), Pad::DOWN);
        for i in 1..16 {
            let key = tick(Some(0), (i == 2 || i == 12).then_some((294, 229)));
            assert_eq!(key, if i == 1 { Pad::DOWN } else { none });
        }
        for _ in 0..2 {
            assert_eq!(tick(Some(1), None), Pad::DOWN);
        }
        for _ in 0..10 {
            assert_eq!(tick(Some(2), None), none);
        }
        assert_eq!(tick(Some(2), Some((3, 130))), none);
        assert_eq!(tick(Some(2), None), none);
        assert_eq!(tick(Some(2), confirm), Pad::A);
        assert_eq!(tick(Some(2), None), Pad::A);
        assert_eq!(tick(Some(2), None), none);
    }

    #[test]
    fn file_click_excludes_gaps_inactive_keys_and_covered_slots() {
        let mut picker = FileClick::default();
        let mut list = FileList {
            focus: Some(1),
            scroll: true,
            keys: [false, true, true],
        };
        let mut buttons = Pad::empty();
        for xy in [
            (3, 13),
            (2, 15),
            (305, 171),
            (99, 71),
            (64, 129),
            (305, 187),
            (188, 219),
            (188, 226),
            (211, 229),
            (213, 229),
            (264, 229),
            (265, 228),
            (266, 229),
            (317, 238),
        ] {
            picker.poll(Some(list), Some(xy), &mut buttons);
            picker.poll(Some(list), None, &mut buttons);
            assert!(buttons.is_empty());
        }
        list.scroll = false;
        for xy in [(45, 24), (56, 184), (312, 28), (312, 182)] {
            picker.poll(Some(list), Some(xy), &mut buttons);
            picker.poll(Some(list), None, &mut buttons);
            assert!(buttons.is_empty());
        }
        picker.poll(Some(list), Some((214, 222)), &mut buttons);
        assert_eq!(buttons, Pad::B);
        buttons = Pad::empty();
        picker.poll(None, Some((290, 230)), &mut buttons);
        picker.poll(Some(list), None, &mut buttons);
        assert!(buttons.is_empty());
    }

    #[test]
    fn map_tap_expires_after_one_poll_or_a_change_of_input() {
        let mut tap = MapTap::default();
        let map = Some("map");
        let floor = Some((304, 152));
        let poll = |tap: &mut MapTap, page, press, mut touch| {
            tap.poll(page, press, &mut touch);
            touch
        };
        assert_eq!(poll(&mut tap, map, true, floor), floor);
        assert_eq!(poll(&mut tap, map, false, None), floor);
        assert_eq!(poll(&mut tap, map, false, None), None);
        for page in [Some("field"), Some("legend"), Some("choice"), None] {
            poll(&mut tap, map, true, floor);
            assert_eq!(poll(&mut tap, page, false, None), None);
            assert_eq!(poll(&mut tap, map, false, None), None);
        }
        poll(&mut tap, map, true, floor);
        let moved = Some((123, 67));
        assert_eq!(poll(&mut tap, map, false, moved), moved);
        assert_eq!(poll(&mut tap, map, false, None), None);
        poll(&mut tap, map, true, floor);
        assert_eq!(poll(&mut tap, map, true, None), None);
        poll(&mut tap, Some("field"), true, Some((178, 226)));
        assert_eq!(poll(&mut tap, Some("field"), false, None), None);
    }

    #[test]
    fn closing_another_floor_returns_once_unless_interrupted() {
        let mut home = MapReturn::default();
        let mut poll =
            |closing, back, active| home.poll(closing, back, active, &mut InputState::default());
        assert!(!poll(true, false, true));
        for _ in 0..8 {
            assert!(!poll(false, true, true));
        }
        assert!(poll(false, true, true));
        assert!(!poll(false, true, true));
        assert!(!poll(true, true, true));
        assert!(poll(false, true, true));
        assert!(!poll(true, false, true));
        assert!(!poll(false, false, false));
        for _ in 0..20 {
            assert!(!poll(false, true, true));
        }
    }

    #[test]
    fn recenter_releases_one_turn_only_when_the_field_is_ready() {
        for (buttons, x) in [(Pad::RIGHT, 0.), (Pad::empty(), -1.)] {
            let turn = InputState {
                buttons,
                circle_x: x,
                ..Default::default()
            };
            let mut home = MapReturn::default();
            let mut idle = InputState::default();
            for _ in 0..10 {
                home.poll(false, true, false, &mut idle);
            }
            home.poll(true, true, true, &mut idle);
            let mut tap = turn;
            assert!(home.poll(false, true, true, &mut tap));
            assert_eq!(tap, idle);
            for t in 0..30 {
                let mut next = InputState::default();
                assert!(!home.poll(false, t < 12, true, &mut next));
                assert_eq!(next, if matches!(t, 22 | 23) { turn } else { idle });
                assert_eq!(home.recentering(), t < 23);
            }
            home.poll(true, false, true, &mut idle);
            assert!(!home.recentering());
            tap = turn;
            home.poll(false, false, true, &mut tap);
            assert_eq!(tap, turn);
        }
    }

    #[test]
    fn a_modal_or_different_action_cancels_a_turn_after_closing_the_map() {
        for action in [None, Some(Pad::A), Some(Pad::UP)] {
            let mut home = MapReturn::default();
            let mut tap = InputState {
                buttons: Pad::LEFT,
                ..Default::default()
            };
            home.poll(true, true, true, &mut tap);
            assert!(tap.buttons.is_empty());
            for _ in 0..10 {
                home.poll(false, true, true, &mut tap);
            }
            tap.buttons = action.unwrap_or_default();
            home.poll(false, false, action.is_some(), &mut tap);
            assert_eq!(tap.buttons, action.unwrap_or_default());
            let mut next = InputState::default();
            for _ in 0..20 {
                assert!(!home.poll(false, false, true, &mut next));
                assert_eq!(next, InputState::default());
            }
        }
    }

    #[test]
    fn a_held_map_key_cannot_leave_a_second_turn_behind() {
        let mut home = MapReturn::default();
        let right = InputState {
            buttons: Pad::RIGHT,
            ..Default::default()
        };
        // Hold from the map, release before returning. Then start a
        // new turn after closing, change direction and keep it held.
        for held_before in [true, false] {
            for _ in 0..10 {
                let mut input = if held_before {
                    right
                } else {
                    InputState::default()
                };
                home.poll(false, true, false, &mut input);
            }
            let mut tap = right;
            home.poll(true, true, true, &mut tap);
            let mut next = InputState::default();
            if !held_before {
                next.buttons = Pad::LEFT;
            }
            for tick in 0..30 {
                let mut input = if tick < 22 {
                    next
                } else {
                    InputState::default()
                };
                assert_eq!(home.poll(false, tick < 6, true, &mut input), tick == 0);
                assert_eq!(
                    input,
                    if (16..22).contains(&tick) {
                        next
                    } else {
                        InputState::default()
                    }
                );
            }
        }
    }

    #[test]
    fn pending_turn_expires_if_the_map_never_returns() {
        let mut home = MapReturn::default();
        for tick in 0..90 {
            let mut input = InputState::default();
            if tick == 1 {
                input.circle_x = 1.;
            }
            assert_eq!(home.poll(tick == 0, tick < 65, true, &mut input), tick == 8);
            assert_eq!(input, InputState::default());
        }
    }

    #[test]
    fn scroll_press_stops_when_switching_articles_or_input_devices() {
        let mut click = LessonClick::default();
        for (direction, button) in [(1, Pad::UP), (-1, Pad::DOWN)] {
            click.scroll(direction);
            let mut pad = Pad::empty();
            click.poll(true, true, false, true, &mut pad);
            assert_eq!(pad, Pad::Y | button);
            pad = Pad::empty();
            click.poll(true, false, false, false, &mut pad);
            assert!(pad.is_empty());
            click.scroll(direction);
            pad = Pad::B;
            click.poll(true, true, false, true, &mut pad);
            assert_eq!(pad, Pad::B);
            pad = Pad::empty();
            click.poll(true, true, false, false, &mut pad);
            assert!(pad.is_empty());
        }
    }
    #[test]
    fn lesson_clicks_hold_hide_and_release_confirm() {
        let mut click = LessonClick::default();
        let poll = |click: &mut LessonClick, active, held, edge| {
            let mut buttons = Pad::empty();
            click.poll(active, false, held, edge, &mut buttons);
            buttons
        };
        for x in [26, 122, 187, 265, 319] {
            click.press(Some((x, 230)));
            assert!(poll(&mut click, true, true, true).is_empty());
        }
        click.press(Some((80, 230)));
        assert_eq!(poll(&mut click, true, true, true), Pad::R);
        assert_eq!(poll(&mut click, false, true, false), Pad::R);
        assert!(poll(&mut click, false, false, false).is_empty());
        for (x, button) in [(238, Pad::B), (292, Pad::A)] {
            click.press(Some((x, 230)));
            assert_eq!(poll(&mut click, true, false, true), button);
            assert_eq!(poll(&mut click, true, false, false), button);
            assert!(poll(&mut click, true, false, false).is_empty());
            click.press(Some((x, 230)));
            assert_eq!(poll(&mut click, true, true, true), button);
            assert!(poll(&mut click, false, true, false).is_empty());
            assert!(poll(&mut click, true, true, false).is_empty());
        }
    }
    #[test]
    fn brief_answer_tap_covers_two_ticks_without_following_a_new_cursor() {
        let mut tap = AnswerTap::default();
        let rows = ChoiceRows {
            first: 63,
            last: 83,
            focus: 63,
        };
        for (next, pulse) in [
            (Some(rows), true),
            (None, false),
            (Some(ChoiceRows { focus: 83, ..rows }), false),
        ] {
            let mut buttons = Pad::A;
            tap.poll(Some(rows), true, &mut buttons);
            buttons = Pad::empty();
            tap.poll(next, false, &mut buttons);
            assert_eq!(buttons.contains(Pad::A), pulse);
            buttons = Pad::empty();
            tap.poll(Some(rows), false, &mut buttons);
            assert!(buttons.is_empty());
        }
    }

    #[test]
    fn command_clicks_stop_at_a_new_grid_or_lost_focus() {
        let mut pointer = CommandClick::default();
        let mut grid = CommandGrid {
            focus: 0,
            enabled: 0x1f,
        };
        let mut keys = Pad::empty();
        pointer.click(grid, 4);
        pointer.poll(Some(grid), &mut keys);
        assert_eq!(keys, Pad::DOWN);
        keys = Pad::empty();
        grid.focus = 4;
        pointer.click(grid, 4);
        pointer.poll(Some(grid), &mut keys);
        assert_eq!(keys, Pad::DOWN);
        pointer.poll(None, &mut Pad::empty());
        keys = Pad::empty();
        pointer.poll(Some(grid), &mut keys);
        assert!(keys.is_empty());
        pointer.click(grid, 4);
        pointer.poll(Some(grid), &mut keys);
        assert_eq!(keys, Pad::A);
        keys = Pad::empty();
        grid.enabled = 7;
        grid.focus = 0;
        pointer.poll(Some(grid), &mut keys);
        assert!(keys.is_empty());
    }

    #[test]
    fn grid_switches_column_before_crossing_into_a_short_row() {
        let mut pointer = CommandClick::default();
        let mut grid = CommandGrid {
            focus: 3,
            enabled: 0b0011_1111,
        };
        assert_eq!(grid.at(126, 160), Some(5));
        assert_eq!(grid.at(200, 160), None);
        assert_eq!(grid.at(0, 0), None);
        pointer.click(grid, 5);
        for i in 0..40 {
            match i {
                7 => grid.focus = 2,
                14 => grid.focus = 1,
                21 => grid.focus = 5,
                _ => {}
            }
            let mut keys = Pad::empty();
            pointer.poll(Some(grid), &mut keys);
            assert!(!keys.contains(Pad::A));
            assert_eq!(keys.contains(Pad::LEFT), matches!(i,0..=4|7..=11));
            assert_eq!(keys.contains(Pad::DOWN), matches!(i, 14..=18));
        }
        pointer.click(grid, 5);
        let mut keys = Pad::empty();
        pointer.poll(Some(grid), &mut keys);
        assert!(keys.contains(Pad::A));
        keys = Pad::empty();
        pointer.poll(None, &mut keys);
        pointer.poll(Some(grid), &mut keys);
        assert!(keys.is_empty());
    }
    #[test]
    fn destination_hit_areas_follow_highlight_and_bevels() {
        let rows = ChoiceRows {
            first: 31,
            focus: 139,
            last: 157,
        };
        let press = |x, y| {
            let mut s = Selection::default();
            s.destination(rows, x, y);
            let mut pad = Pad::empty();
            s.poll(Some(rows), &mut pad);
            pad
        };
        for y in 127..=148 {
            assert_eq!(press(160, y), Pad::A);
        }
        for (x, y) in [
            (93, 24),
            (86, 40),
            (118, 41),
            (83, 134),
            (229, 148),
            (160, 166),
        ] {
            assert!(press(x, y).is_empty(), "{x} {y}");
        }
        assert_eq!(press(94, 24), Pad::UP);
        assert_eq!(press(160, 126), Pad::UP);
        assert_eq!(press(160, 150), Pad::DOWN);
        assert_eq!(press(225, 165), Pad::DOWN);
        assert!(press(226, 165).is_empty());
    }

    #[test]
    fn disembark_cancels_on_takeover_or_loss_of_focus() {
        let rows = ChoiceRows {
            first: 31,
            focus: 31,
            last: 157,
        };
        for (during, mut held) in [(None, Pad::empty()), (Some(rows), Pad::UP)] {
            let mut s = Selection::default();
            let mut buttons = Pad::empty();
            s.destination(rows, 160, 157);
            s.poll(Some(rows), &mut buttons);
            assert_eq!(buttons, Pad::DOWN);
            s.poll(during, &mut held);
            assert!(!held.contains(Pad::DOWN));
            buttons = Pad::empty();
            s.poll(Some(rows), &mut buttons);
            assert!(buttons.is_empty());
        }
    }

    #[test]
    fn navigation_is_not_confirmation() {
        let mut cursor = Selection::default();
        let mut rows = ChoiceRows {
            first: 63,
            last: 123,
            focus: 123,
        };
        cursor.click(rows, 63);
        for i in 0..46 {
            if [8, 17, 27].contains(&i) {
                rows.focus -= 20
            }
            let mut buttons = Pad::empty();
            cursor.poll(Some(rows), &mut buttons);
            assert_eq!(buttons.contains(Pad::UP), matches!(i,0..=4|8..=12|17..=21));
            assert!(!buttons.contains(Pad::A));
        }
        cursor.click(rows, 63);
        let mut buttons = Pad::empty();
        cursor.poll(Some(rows), &mut buttons);
        assert!(buttons.contains(Pad::A));
        buttons = Pad::empty();
        cursor.poll(None, &mut buttons);
        cursor.poll(Some(rows), &mut buttons);
        assert!(buttons.is_empty())
    }
}
