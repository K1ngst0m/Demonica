//! Action playback keeps the name, resources, statuses and hit positions
//! live. Only the faces come from the turn's unobscured command screen.
use super::*;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Effect {
    #[default]
    None,
    Hit,
    Recovery,
    Assist,
    Boost,
}

#[derive(Default)]
struct Member {
    face: Option<(u32, Screen)>,
    card: Option<(bool, Effect, Screen)>,
    flash: Option<(Effect, u64)>,
}

#[derive(Default)]
pub(super) struct Team {
    members: [Member; 4],
    last: u64,
    boosts: u8,
    actor: u8,
    playing: bool,
}

impl Team {
    pub(super) fn advance(&mut self, plan: &mut Layout, g: &Grid<'_>, frame: u64, hud: Hud) {
        if !hud.search
            || hud.style != Style::Immersive
            || frame != self.last + 1
            || matches!(plan.page, "analysis" | "field")
        {
            *self = Self::default();
        }
        self.last = frame;
        if !hud.search || hud.style != Style::Immersive {
            return;
        }
        if matches!(plan.page, "battle" | "target")
            && !hud.dialogue
            && !plan.reserve_picker
            && hud.action_members == 0
            && g.roster()
        {
            // Hold the LCD by reference. Make a small card only once playback
            // begins, after any white confirmation flash or target overlay.
            for (i, member) in self.members.iter_mut().enumerate() {
                let name = hud.cards.names[i];
                member.face = (name != 0 && g.occupied(i)).then(|| (name, g.0.clone()));
                member.card = None;
                member.flash = None;
            }
            self.playing = false;
        }
        if plan.page != "action" || plan.action_slots == 0 {
            return;
        }
        let cards = hud.cards;
        let assists = g.assists(plan.action_slots, cards.actor);
        let gained = if self.playing {
            cards.boost & !self.boosts
        } else {
            0
        };
        self.playing = true;
        self.boosts = cards.boost;
        let previous_actor = std::mem::replace(&mut self.actor, cards.actor);
        // Replace each fallback rail independently. Never borrow the next
        // portrait across an empty or newly summoned slot.
        plan.parts.truncate(1);
        for (i, member) in self.members.iter_mut().enumerate() {
            let Some(center) = plan.action_center(i) else {
                continue;
            };
            let x = center - 36.;
            let bit = 1 << i;
            let src = 2. + 79. * i as f32;
            let Some((_, face)) = member
                .face
                .as_ref()
                .filter(|(name, image)| *name == cards.names[i] && image.1 == g.0 .1)
            else {
                plan.badge([src, 14., 79., 25.], x, 217.5, 0.9);
                continue;
            };
            let actor = cards.actor & bit != 0;
            // A flash can be shorter than its floating numbers. Latch it
            // per recipient, including simultaneous HP changes on a group.
            if cards.damage & bit != 0 {
                member.flash = Some((Effect::Hit, frame + 9));
            } else if cards.recovery & bit != 0 {
                member.flash = Some((Effect::Recovery, frame + 18));
            } else if gained & bit != 0 {
                member.flash = Some((Effect::Boost, frame + 38));
            } else if assists & bit != 0 {
                member.flash = Some((Effect::Assist, frame + 24));
            } else if previous_actor != cards.actor
                && matches!(member.flash, Some((Effect::Assist, _)))
            {
                member.flash = None;
            }
            let effect = member
                .flash
                .filter(|&(kind, end)| {
                    frame <= end && (kind != Effect::Assist || !actor && cards.actor != 0)
                })
                .map_or(Effect::None, |f| f.0);
            if !member
                .card
                .as_ref()
                .is_some_and(|c| (c.0, c.1) == (actor, effect))
            {
                member.card = Some((actor, effect, card(face, i, actor, effect)));
            }
            let image = member.card.as_ref().unwrap().2.clone();
            plan.action_card(src, x, image, cards.icons[i]);
        }
    }
}

impl Grid<'_> {
    // A full-party spell can also tint the plates. The attacker never
    // participates in its own follow-up, so use that slot as a control.
    fn assists(&self, slots: u8, actor: u8) -> u8 {
        if actor & slots == 0 {
            return 0;
        }
        let mut mask = 0;
        for i in 0..4 {
            let bit = 1 << i;
            if slots & bit != 0 && self.coop(i) {
                if bit & actor != 0 {
                    return 0;
                }
                mask |= bit;
            }
        }
        mask
    }

    // The co-op colour wash reaches both margins above the HP row.
    // Ignore lettering and the small blue glint on an idle card.
    fn coop(&self, i: usize) -> bool {
        [7, 75].into_iter().all(|u| {
            let [r, g, b] = self.rgb(79 * i + u, 19).map(u16::from);
            // Chaos flashes red to orange, even after the dark
            // nameplate attenuates the flash. Gold buffs are closer to 1:1.
            (g > 27 && r.max(b) < 17)
                || (r > 36 && b < 20 && (r * 2..=r * 6).contains(&(g * 10)))
                || (b > 50 && r.max(g) < 24)
        })
    }
}

impl Layout {
    pub(super) fn action_center(&self, i: usize) -> Option<f32> {
        let bit = 1 << i;
        let before = (self.action_slots & (bit - 1)).count_ones() as f32;
        (self.action_slots & bit != 0)
            .then_some(200. + 72. * (before + 0.5) - 36. * self.action_slots.count_ones() as f32)
    }

    fn action_card(&mut self, src: f32, x: f32, image: Screen, icons: u8) {
        let rim = self.rims.len();
        self.badge([0., 0., image.1 as f32, image.2 as f32], x, 217.5, 1.);
        let p = self.parts.last_mut().unwrap();
        p.rim = Some(rim);
        p.dest[2..].copy_from_slice(&[72., 22.5]);
        self.rims.push(image);

        // The name remains one LCD part so the HD run can be composed
        // across it. Keep the digit aspect and stretch only empty space.
        self.badge([src + 2., 15.8, 75., 11.], x + 28., 218.6, 0.56);
        for j in 0..2 {
            let a = src + 3. + 37. * j as f32;
            let y = 225. + 7. * j as f32;
            for (u, w, left, width) in [(0., 13., 0., 9.), (13., 5., 9., 18.), (18., 18., 27., 13.)]
            {
                let h = if u < 18. { 7. } else { 8. };
                self.badge([a + u, 28., w, h], x + 29. + left, y, 0.68);
                self.parts.last_mut().unwrap().dest[2] = width;
            }
            // The full bar is a single linear sample independent of the
            // label and of how many digits the guest drew on top of it.
            self.badge([a + 1., 36., 34., 1.], x + 29., y + 5.44, 1.);
            self.parts.last_mut().unwrap().dest[2..].copy_from_slice(&[40., 1.33]);
        }
        if icons > 0 {
            let width = f32::from(icons.min(72));
            let scale = (25. / width).min(0.56);
            self.badge(
                [src + 3., 52., width, 12.],
                x + 27. - width * scale,
                238.65 - 12. * scale,
                scale,
            );
        }
    }
}

const GOLD: [u8; 3] = [255, 235, 65];
const RED: [u8; 3] = [255, 106, 57];
const MINT: [u8; 3] = [105, 254, 182];
const CYAN: [u8; 3] = [91, 238, 255];
const BLACK: [u8; 3] = [2, 9, 17];

// A 52 × 42 crop fills 26 × 21 logical units. Keep native texels at
// every render scale. The small frame is static between cue changes.
fn card(face: &Screen, slot: usize, actor: bool, effect: Effect) -> Screen {
    let k = face.2 as usize / 240;
    let w = 144 * k;
    let h = 45 * k;
    let mut data = vec![0; w * h * 4];
    let accent = match effect {
        Effect::None => [66, 135, 202],
        Effect::Hit => RED,
        Effect::Recovery | Effect::Boost => MINT,
        Effect::Assist => CYAN,
    };
    let trim = if actor && effect != Effect::Hit {
        GOLD
    } else {
        accent
    };
    for y in 0..h {
        for x in 0..w {
            let (u, v) = ((x / k) as i32, (y / k) as i32);
            let side = u.min(143 - u);
            let edge = side.min(v.min(44 - v));
            let mut rgb = if (3..55).contains(&u) && (2..44).contains(&v) {
                let pos = 4 * ((y + 25 * k) * face.1 as usize + x + (13 + slot * 79) * k);
                let mut col: [u8; 3] = face.0[pos..pos + 3].try_into().unwrap();
                if effect != Effect::None {
                    for (c, a) in col.iter_mut().zip(accent) {
                        *c = ((u16::from(*c) * 3 + u16::from(a)) / 4) as u8;
                    }
                }
                col
            } else {
                BLACK
            };
            if edge == 1 || edge == 2 && (actor || effect != Effect::None) {
                rgb = trim
            }
            if effect == Effect::Hit && (side + (v - 22).abs() / 2 - 6).abs() <= 1 && side < 8 {
                rgb = RED
            }
            if (3..20).contains(&u)
                && (3..13).contains(&v)
                && u + v < 28
                && (actor || effect != Effect::None && effect != Effect::Hit)
            {
                let (a, b) = (u - 4, v - 7);
                rgb = if actor {
                    if (0..12).contains(&a) && (a % 6 + b.abs() - 4).abs() <= 1 {
                        GOLD
                    } else {
                        BLACK
                    }
                } else if effect == Effect::Assist {
                    if ((a - 3).abs().min((a - 10).abs()) + b.abs() - 3).abs() <= 1 {
                        CYAN
                    } else {
                        BLACK
                    }
                } else if symbol(a, b, effect) {
                    MINT
                } else {
                    BLACK
                };
            }
            if actor
                && matches!(effect, Effect::Boost | Effect::Recovery)
                && (3..15).contains(&u)
                && (32..42).contains(&v)
            {
                rgb = if symbol(u - 4, v - 37, effect) {
                    MINT
                } else {
                    BLACK
                };
            }
            let offset = 4 * (y * w + x);
            data[offset..offset + 3].copy_from_slice(&rgb);
            data[offset + 3] = 255;
        }
    }
    (Arc::new(data), w as u32, h as u32)
}

fn symbol(x: i32, y: i32, effect: Effect) -> bool {
    let d = (x - 5).abs();
    match effect {
        Effect::Boost => (d - y - 2).abs() <= 1 && d <= 4,
        Effect::Recovery => d <= 1 && y.abs() <= 4 || d <= 4 && y.abs() <= 1,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn co_op_requires_a_wash_on_both_sides_of_the_same_name() {
        let mut data = vec![0; 320 * 240 * 4];
        for (i, pair) in [
            [[104, 52, 7], [75, 39, 7]],  // Chaos
            [[2, 53, 7], [2, 40, 9]],     // Neutral
            [[96, 80, 54], [66, 51, 25]], // party buff
            [[2, 70, 7], [2, 5, 7]],      // only one side
        ]
        .into_iter()
        .enumerate()
        {
            for (x, rgb) in [7, 75].into_iter().zip(pair) {
                let at = 4 * (19 * 320 + i * 79 + x);
                data[at..at + 3].copy_from_slice(&rgb);
            }
        }
        let source = (Arc::new(data), 320, 240);
        assert_eq!(
            [0, 1, 2, 3].map(|i| Grid(&source).coop(i)),
            [true, true, false, false]
        );
    }

    #[test]
    fn a_party_spell_does_not_start_a_follow_up_on_the_other_cards() {
        let mut data = vec![0; 320 * 240 * 4];
        for (i, pair) in [
            [[55, 26, 8], [78, 38, 9]],
            [[80, 39, 0], [99, 48, 0]],
            [[102, 49, 0], [99, 49, 0]],
            [[87, 42, 4], [18, 8, 0]],
        ]
        .into_iter()
        .enumerate()
        {
            for (x, rgb) in [7, 75].into_iter().zip(pair) {
                let at = 4 * (19 * 320 + i * 79 + x);
                data[at..at + 3].copy_from_slice(&rgb);
            }
        }
        let source = (Arc::new(data), 320, 240);
        assert_eq!(Grid(&source).assists(15, 1), 0);
        assert_eq!(Grid(&source).assists(15, 0), 0);
        assert_eq!(Grid(&source).assists(15, 8), 7);
        assert_eq!(Grid(&source).assists(13, 8), 5);
    }

    #[test]
    fn another_members_attack_keeps_the_rails_under_a_talk_coloured_flash() {
        let mut data = vec![0; 320 * 240 * 4];
        for y in 2..10 {
            let start = 4 * (y * 320 + 4);
            data[start..start + 32].fill(155);
        }
        let screen = (Arc::new(data), 320, 240);
        assert!(Grid(&screen).talking());
        let mut hud = Hud::default();
        hud.search = true;
        hud.action_members = 15;
        hud.cards.actor = 8;
        assert_eq!(
            Layout::new(&screen, false, false, hud, false).page,
            "action"
        );
        hud.cards.actor = 1;
        assert_ne!(
            Layout::new(&screen, false, false, hud, false).page,
            "action"
        );
        hud.cards.actor = 8;
        hud.dialogue = true;
        assert_ne!(
            Layout::new(&screen, false, false, hud, false).page,
            "action"
        );
    }

    fn playback() -> Layout {
        let mut plan = Layout::empty("action");
        plan.add(false, TOP, 0., 0., 1.);
        plan.vitals(0b1101);
        plan
    }

    #[test]
    fn align_portraits_and_feedback_across_a_vacant_slot() {
        let mut plan = playback();
        assert_eq!(
            [0, 1, 2, 3].map(|i| plan.action_center(i)),
            [Some(128.), None, Some(200.), Some(272.)]
        );
        let screen = (Arc::new(vec![0; 320 * 240 * 4]), 320, 240);
        let mut hud = Hud::default();
        hud.style = Style::Immersive;
        hud.search = true;
        hud.cards.names = [11, 0, 33, 44];
        hud.cards.actor = 4;
        hud.cards.damage = 9;
        let mut team = Team::default();
        for i in [0, 2, 3] {
            team.members[i].face = Some((hud.cards.names[i], screen.clone()));
        }
        team.advance(&mut plan, &Grid(&screen), 1, hud);
        assert_eq!(plan.rims.len(), 3);
        for (slot, rim) in [(0, 0), (2, 1), (3, 2)] {
            let tile = plan.parts.iter().find(|p| p.rim == Some(rim)).unwrap();
            assert_eq!(tile.dest[0] + 36., plan.action_center(slot).unwrap());
            assert!(!tile.active);
            let border = 4 * (144 + 72);
            assert_eq!(
                plan.rims[rim].0[border..border + 3],
                if slot == 2 { GOLD } else { RED }
            );
        }
        hud.cards.damage = 0;
        hud.cards.names[2] = 99;
        hud.cards.recovery = 1;
        let mut next = playback();
        team.advance(&mut next, &Grid(&screen), 2, hud);
        assert_eq!(next.rims.len(), 2);
        assert!(next
            .parts
            .iter()
            .any(|p| p.source == [160., 14., 79., 25.] && p.dest[0] == 164.));
        assert!(matches!(team.members[0].flash, Some((Effect::Recovery, _))));
        assert!(matches!(team.members[3].flash, Some((Effect::Hit, _))));
        let mut skipped = playback();
        team.advance(&mut skipped, &Grid(&screen), 4, hud);
        assert!(skipped.rims.is_empty());
        assert_eq!(skipped.parts.len(), 4);
    }
}
