//! AJ9E sends the two LCDs as separate streams of layered immediate quads.
//! Match in display space, after fitting and lettering. Discrete atlas frames,
//! text, depth and all guest data always come from the current picture.
use super::{Vertex, BOTTOM, TOP};
use std::cell::{Cell, RefCell};
use zakuro_gpu::{
    registers::*,
    shader::{ShaderUnit, Vec4},
    Gpu,
};

type Points = [[Vec4; 2]; 4];

#[derive(Clone, Copy)]
struct Draw {
    material: [u32; 5],
    uv: [[f32; 2]; 4],
    points: Points,
}

impl Draw {
    fn between(&self, now: &Self, layer: usize) -> Option<Points> {
        if self.material != now.material || self.uv != now.uv || self.points == now.points {
            return None;
        }
        let dx = now.points[0][0][0] - self.points[0][0][0];
        let dy = now.points[0][0][1] - self.points[0][0][1];
        // The mission panel slides by up to 130 pixels per step. Other
        // long jumps are typically a reordered list or a reused tile.
        let limit = if matches!(layer, 42 | 154 | 155) {
            144.
        } else {
            48.
        };
        if !(dx.abs() <= limit && dy.abs() <= 48.) {
            return None;
        }
        let mut out = now.points;
        for (v, before) in out.iter_mut().zip(self.points) {
            let [x, y, z, w] = v[0];
            let [bx, by, bz, bw] = before[0];
            // No flipping, wrapping or morphing unrelated fragments.
            if z != bz || w != bw || !((x - bx - dx).abs() <= 12. && (y - by - dy).abs() <= 12.) {
                return None;
            }
            v[0][0] = (x + bx) * 0.5;
            v[0][1] = (y + by) * 0.5;
            for (c, b) in v[1].iter_mut().zip(before[1]) {
                if !((*c - b).abs() <= 0.4) {
                    return None;
                }
                *c = (*c + b) * 0.5;
            }
        }
        Some(out)
    }
}

// Each layer advances independently. A glyph added by the typewriter
// cannot renumber a window or the party underneath it.
#[derive(Default)]
struct Layer {
    tick: u64,
    count: usize,
    draws: Vec<Draw>,
}

impl Layer {
    fn push(&mut self, tick: u64, layer: usize, draw: Draw) -> Option<Points> {
        if self.tick != tick {
            self.draws
                .truncate(if tick == self.tick + 2 { self.count } else { 0 });
            self.tick = tick;
            self.count = 0;
        }
        let i = self.count;
        self.count += 1;
        if let Some(old) = self.draws.get_mut(i) {
            std::mem::replace(old, draw).between(&draw, layer)
        } else {
            self.draws.push(draw);
            None
        }
    }
}

thread_local! {
    static TICK: Cell<u64> = const { Cell::new(0) };
    static LAYERS: RefCell<Vec<Layer>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn begin(gpu: &mut Gpu) {
    TICK.set(TICK.get() + 1);
    gpu.quad_midpoint = gpu.interpolates().then_some(sample);
}

fn sample(r: &[u32], vs: &ShaderUnit, v: &[Vertex; 4]) -> Option<Points> {
    if vs.program.get(vs.entry_point as usize) != Some(&0x90000006) {
        return None;
    }
    let offset = match r[REG_FRAMEBUFFER_DIMENSIONS] {
        TOP => 0,
        BOTTOM => 257,
        _ => return None,
    };
    let layer = (v[0][0][2] * 256.).round() as usize;
    // A counter can gain a digit or the HUD can reorder its drawing
    // batches. Adjacent identical glyphs would then trade places. Keep
    // party readouts on their native anchors. Floating hit numbers use
    // their own effect atlas and slot-based motion.
    if layer > 256
        || (offset != 0 && matches!(layer, 243 | 244) && v.iter().all(|p| p[0][1] <= 96.))
        || (offset == 0 && layer == 43 && matches!(r[REG_TEXTURE0_DIMENSIONS], 0x400020 | 0x800400))
        || (layer == 155 && super::BATCH.get().rewards.showing)
    {
        return None;
    }
    let draw = Draw {
        material: [
            REG_COLOR_BUFFER_ADDRESS,
            REG_TEXTURE_CONFIG,
            REG_TEXTURE0_DIMENSIONS,
            REG_TEXTURE0_ADDRESS,
            REG_BLEND_FUNC,
        ]
        .map(|i| r[i]),
        uv: std::array::from_fn(|i| [v[i][2][0], v[i][2][1]]),
        points: std::array::from_fn(|i| [v[i][0], v[i][1]]),
    };
    LAYERS.with_borrow_mut(|layers| {
        if layers.is_empty() {
            layers.resize_with(514, Layer::default);
        }
        layers[offset + layer].push(TICK.get(), layer, draw)
    })
}

/// Layout detection and input always see the real LCD. Hold that read
/// for the second refresh of the same flip, even when its midpoint was
/// presented. Never reuse an image after a skipped capture or live toggle.
#[derive(Default)]
pub(crate) struct Lower {
    flip: (u32, u64),
    pub between: bool,
    saved: Option<zakuro_core::Screen>,
}

impl Lower {
    pub fn advance(&mut self, gpu: &Gpu, frame: u64) {
        let address = gpu.framebuffers[1].address_left();
        self.between = false;
        if self.flip.0 != address {
            self.between = gpu.interpolates() && self.flip.1 != 0 && self.flip.1 + 2 == frame;
            self.flip = (address, frame);
            self.saved = None;
        } else if frame != self.flip.1 + 1 || !gpu.interpolates() {
            self.saved = None;
        }
    }

    pub fn original(&mut self, s: &mut zakuro_core::System) -> zakuro_core::Screen {
        use zakuro_common::Screen::Bottom;
        if let Some(saved) = self.saved.take() {
            return saved;
        }
        if let Some(lcd) = s.upright_screen(Bottom, false) {
            if self.between {
                self.saved = Some(lcd.clone());
            }
            lcd
        } else {
            s.read_screen_scaled(Bottom)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_stops_at_a_cut_a_missing_draw_or_a_new_sprite_cell() {
        let mut history = Layer::default();
        let mut entry = Draw {
            material: [1; 5],
            uv: [[0.; 2]; 4],
            points: [[[0.; 4]; 2]; 4],
        };
        assert!(history.push(1, 32, entry).is_none());
        for p in &mut entry.points {
            p[0][0] = 8.;
            p[1][3] = 0.25;
        }
        let middle = history.push(3, 32, entry).unwrap();
        assert_eq!((middle[0][0][0], middle[0][1][3]), (4., 0.125));
        for p in &mut entry.points {
            p[0][0] = 16.;
        }
        entry.uv[0][1] = 0.5;
        assert!(history.push(5, 32, entry).is_none());
        for p in &mut entry.points {
            p[0][0] = 24.;
        }
        assert!(history.push(9, 32, entry).is_none());
        for p in &mut entry.points {
            p[0][0] = 130.;
        }
        assert!(history.push(11, 32, entry).is_none());
    }

    #[test]
    fn repeated_ones_on_a_party_counter_are_not_motion() {
        let mut r = [0; 0x300];
        r[REG_FRAMEBUFFER_DIMENSIONS] = BOTTOM;
        r[REG_TEXTURE0_DIMENSIONS] = 0x400020;
        let mut vs = ShaderUnit::new();
        vs.program[0] = 0x90000006;
        for (tick, x) in [(10, 221.), (12, 225.)] {
            TICK.set(tick);
            let mut quad = [[[0.; 4]; 16]; 4];
            for p in &mut quad {
                p[0] = [x, 28., 243. / 256., 1.];
            }
            assert!(sample(&r, &vs, &quad).is_none());
        }
    }
}
