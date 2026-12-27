//! Battle nameplates, highlighted rail, impact flashes and persistent badges.
//! These are guest draws. The queued command is not necessarily the actor.
use super::Vertex;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Cards {
    pub names: [u32; 4],
    pub actor: u8,
    pub entering: bool,
    pub damage: u8,
    pub recovery: u8,
    pub icons: [u8; 4],
    pub boost: u8,
}

impl Cards {
    pub(super) fn record(&mut self, layer: i32, dim: u32, v: &[Vertex]) {
        let [x, y, ..] = v[0][0];
        let [r, b, ..] = v[3][0];
        // The command grid has an 80-unit pitch but both name strips and
        // the taller playback cards are spaced at 79-unit intervals.
        let slot = (x - 2.) as usize / 79;
        if slot >= 4 {
            return;
        }
        let bit = 1 << slot;
        let u = x - (2 + 79 * slot) as f32;
        let [red, green, blue, alpha] = v[0][1];
        match (layer, dim) {
            // The first three draws of the tall columns still slide in
            // from the right. Their meters are not at the final anchors.
            (243, 0x800080) if y == 15. && b == 217. && r - x == 77. && u != 1. => {
                self.entering = true;
            }
            (243, 0x800400) if y == 15. && b == 26. => {
                // Use the tiny-font glyph sequence as an identity check.
                // Stale faces must not survive a replacement in the same slot.
                let glyph =
                    (v[0][2][1] * 1024.).round() as u32 * 128 + (v[0][2][0] * 128.).round() as u32;
                self.names[slot] = self.names[slot].wrapping_mul(16777619) ^ (glyph + 1);
            }
            (243, 0x800080)
                if [u, y, r - x, b] == [0., 14., 79., 15.]
                    && green > 0.9
                    && blue > 0.9
                    && alpha > 0.95 =>
            {
                self.actor |= bit
            }
            (41, 0x200020) if [u, y, r - x, b] == [0., 14., 79., 218.] && alpha > 0. => {
                if red > green && green > blue {
                    self.damage |= bit
                } else if blue > green && green > red {
                    self.recovery |= bit
                }
            }
            (243, 0x800040) if y == 52. && b == 64. && r - x == 12. => {
                self.icons[slot] = self.icons[slot].max((r - x + u - 3.) as u8);
                if v[0][2][1] == 36. / 64. {
                    self.boost |= bit
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(x: f32, y: f32, w: f32, bottom: f32) -> [Vertex; 4] {
        let mut v = [[[0.; 4]; 16]; 4];
        v[0][0] = [x, y, 0., 1.];
        v[3][0] = [x + w, bottom, 0., 1.];
        v
    }

    #[test]
    fn playback_separates_actor_and_multiple_targets() {
        let mut cards = Cards::default();
        let mut border = quad(160., 14., 79., 15.);
        border[0][1] = [0., 1., 1., 1.];
        cards.record(243, 0x800080, &border);
        for x in [2., 81., 239.] {
            let mut v = quad(x, 14., 79., 218.);
            v[0][1] = if x == 81. {
                [0., 0.4, 1., 0.5]
            } else {
                [1., 0.4, 0., 0.5]
            };
            cards.record(41, 0x200020, &v);
        }
        assert_eq!((cards.actor, cards.damage, cards.recovery), (4, 9, 2));
        let mut badge = quad(254., 52., 12., 64.);
        badge[0][2][1] = 36. / 64.;
        cards.record(243, 0x800040, &badge);
        assert_eq!((cards.icons, cards.boost), ([0, 0, 0, 24], 8));
    }

    #[test]
    fn identify_name_by_glyphs_and_reject_sliding_gauges() {
        let mut cards = Cards::default();
        for (x, u) in [
            (12., 0.),
            (20., 0.25),
            (91., 0.),
            (99., 0.25),
            (170., 0.25),
            (178., 0.),
        ] {
            let mut v = quad(x, 15., 8., 26.);
            v[0][2][0] = u;
            cards.record(243, 0x800400, &v);
        }
        let [a, b, c, d] = cards.names;
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(d, 0);
        cards.record(243, 0x800080, &quad(82., 15., 77., 217.));
        assert!(!cards.entering);
        cards.record(243, 0x800080, &quad(86., 15., 77., 217.));
        assert!(cards.entering);
    }
}
