//! During playback Redux draws damage and recovery over the lower-screen
//! characters. The two LA8 atlases carry the original digits, units and
//! affinity notices independently of both the character and the hit flash.
use super::Vertex;
use std::cell::RefCell;
use zakuro_common::memory_map::FCRAM_PADDR;
use zakuro_gpu::{
    registers::*,
    texture::{sample_texel, TextureFormat},
};

thread_local! {static DRAW: RefCell<Vec<Glyph>> = const {RefCell::new(Vec::new())};}

#[derive(Default)]
pub struct Hits {
    pub visible: Vec<Glyph>,
    pending: Vec<Glyph>,
}
impl Hits {
    pub fn begin(&self) {
        DRAW.with_borrow_mut(Vec::clear);
    }
    pub fn present(&mut self) {
        std::mem::swap(&mut self.visible, &mut self.pending);
    }
    pub fn submit(&mut self) {
        DRAW.with_borrow_mut(|q| std::mem::swap(q, &mut self.pending));
    }
}

pub struct Glyph {
    offset: usize,
    width: u32,
    u: u32,
    v: u32,
    pub w: u32,
    pub h: u32,
    tint: [f32; 4],
    pub rect: [f32; 4],
    pub hit: usize,
}
pub(super) fn record(r: &[u32], layer: i32, vertices: &[Vertex]) {
    let dim = r[REG_TEXTURE0_DIMENSIONS];
    if !(32..=40).contains(&layer)
        || !matches!(dim, 0x800040 | 0x1000080)
        || r[REG_TEXTURE0_FORMAT] & 15 != 5
    {
        return;
    }
    let [x, y, ..] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    if y < 45. || bottom > 188. || x >= right || y >= bottom {
        return;
    }
    let Some(offset) = r[REG_TEXTURE0_ADDRESS]
        .checked_mul(8)
        .and_then(|a| a.checked_sub(FCRAM_PADDR))
    else {
        return;
    };
    let width = dim >> 16;
    let uv = |p: &Vertex| {
        (
            (p[2][0] * width as f32).round() as u32,
            (p[2][1] * (width / 2) as f32).round() as u32,
        )
    };
    let (u, v) = uv(&vertices[0]);
    let (u2, v2) = uv(&vertices[3]);
    if u >= u2 || v >= v2 || u2 > width || v2 > width / 2 || u2 - u > 80 || v2 - v > 20 {
        return;
    }
    DRAW.with_borrow_mut(|glyphs| {
        glyphs.push(Glyph {
            offset: offset as usize,
            width,
            u,
            v,
            w: u2 - u,
            h: v2 - v,
            tint: vertices[0][1],
            rect: [x, y, right - x, bottom - y],
            hit: (40 - layer) as usize,
        })
    });
}

impl Glyph {
    // Redux offsets both axes on each successive hit, even for HP + MP.
    pub fn anchor(&self) -> (usize, f32, f32) {
        let [x, y, w, _] = self.rect;
        let stagger = 16. * self.hit as f32;
        let slot = ((x + 0.5 * w - stagger) / 80.).floor().clamp(0., 3.) as usize;
        (
            slot,
            x - stagger - (80 * slot + 40) as f32,
            y - stagger - 125.,
        )
    }

    pub fn notice(&self) -> bool {
        self.width == 256
    }

    pub fn paint(&self, ram: &[u8], dst: &mut [u8], stride: usize) {
        let Some(data) = ram.get(self.offset..self.offset + (self.width * self.width) as usize)
        else {
            return;
        };
        for y in 0..self.h {
            for x in 0..self.w {
                let pixel =
                    sample_texel(data, TextureFormat::La8, self.width, self.u + x, self.v + y);
                let at = 4 * (y as usize * stride + x as usize);
                for c in 0..4 {
                    dst[at + c] = (pixel[c] as f32 * self.tint[c]).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_uses_the_presented_frame_and_the_original_party_slot() {
        let mut hits = Hits::default();
        let mut r = [0; 0x300];
        r[REG_TEXTURE0_DIMENSIONS] = 0x800040;
        r[REG_TEXTURE0_FORMAT] = 5;
        r[REG_TEXTURE0_ADDRESS] = FCRAM_PADDR / 8;
        let mut v = [[[0.; 4]; 16]; 4];
        // One digit on the second hit on member four, across an empty slot.
        v[0][0] = [271., 123., 0., 1.];
        v[3][0] = [285., 141., 0., 1.];
        v[0][1] = [1., 0., 0., 0.5];
        v[3][2] = [14. / 128., 18. / 64., 0., 1.];
        hits.begin();
        record(&r, 39, &v);
        record(&r, 243, &v);
        r[REG_TEXTURE0_FORMAT] = 0;
        record(&r, 39, &v);
        hits.submit();
        assert!(hits.visible.is_empty());
        hits.present();
        hits.begin();
        hits.submit();
        assert_eq!(hits.visible.len(), 1);
        let g = &hits.visible[0];
        assert_eq!(g.hit, 1);
        assert_eq!(g.anchor(), (3, -25., -18.));
        let mut dst = [0; 14 * 18 * 4];
        g.paint(&[], &mut dst, 14);
        assert_eq!(dst[0], 0);
        g.paint(&vec![255; 128 * 64 * 2], &mut dst, 14);
        assert_eq!(&dst[..4], &[255, 0, 0, 128]);
        hits.present();
        assert!(hits.visible.is_empty());
    }
}
