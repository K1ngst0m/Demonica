//! Preserve the five-dot artwork by integrating the area of each
//! original square in drawable pixels. At integer scales the inner strokes,
//! the black keyline and the gaps are all exact. At fractional scales only
//! pixels straddling a boundary receive partial coverage.
use super::{Letter, Page};
use crate::hd_font::pack;
use std::borrow::Cow;
use zakuro_gpu::texture::{sample_texel, TextureFormat};

pub(super) struct Source {
    pub page: Page,
    texels: Cow<'static, [[u8; 4]]>,
    pitch: usize,
    scale: usize,
}

// Called only for verified bindings. Retain a single immutable mask per
// content ID even if the title unloads it or reuses a different address.
pub(super) fn remember(sources: &mut Vec<Source>, page: Page, data: &[u8]) {
    use Page::*;
    let (pitch, height) = match page {
        Gauge | Config => (128, 64),
        Moon | Visor => (128, 128),
        Target | Results | TargetList | Fusion => (256, 128),
        Journal | Status => (256, 256),
        _ => return,
    };
    let bytes = if page == Status { 4 } else { 2 };
    if data.len() != pitch * height * bytes || sources.iter().any(|s| s.page == page) {
        return;
    }
    if matches!(page, Target | Results | Fusion | Status | Visor) {
        // Also used by the battle sprites on the guest LCD. This includes
        // the fine curves on the badges as well as the square captions.
        if let Some(mask) = pack::impact(data, pitch as u32) {
            sources.push(Source {
                page,
                pitch: pitch * pack::S,
                scale: pack::S,
                texels: Cow::Borrowed(mask),
            });
            return;
        }
    }
    let fmt = match page {
        Moon => TextureFormat::Rgba4,
        Status => TextureFormat::Rgba8,
        _ => TextureFormat::La8,
    };
    let texels = (0..pitch * height)
        .map(|i| {
            sample_texel(
                data,
                fmt,
                pitch as u32,
                (i % pitch) as u32,
                (i / pitch) as u32,
            )
        })
        .collect();
    sources.push(Source {
        page,
        pitch,
        scale: 1,
        texels: Cow::Owned(texels),
    });
}

impl Source {
    pub(super) fn affinities() -> Self {
        Self {
            page: Page::Status,
            texels: Cow::Borrowed(pack::affinity_strip()),
            pitch: 105 * pack::S,
            scale: pack::S,
        }
    }

    pub(super) fn paint(
        &self,
        data: &mut [u8],
        pitch: u32,
        g: &Letter,
        [left, top]: [f32; 2],
        cell: [u8; 4],
    ) {
        let [u, v, sw, sh] = cell.map(|a| a as usize * self.scale);
        let [x, y, w, h] = g.rect;
        let (x, y) = (x - left, y - top);
        let stride = pitch as usize;
        let rows = data.len() / 4 / stride;
        let (sx, sy) = (sw as f32 / w, sh as f32 / h);
        let span = |pos: f32, step: f32, len: usize| {
            let a = (pos * step).clamp(0., len as f32);
            let b = ((pos + 1.) * step).clamp(0., len as f32);
            (a as usize..b.ceil() as usize)
                .map(move |i| (i, (b.min(i as f32 + 1.) - a.max(i as f32)) / step))
        };
        // ENEMY stays on the LCD for row detection. Cover the original
        // cell under the new ink, leaving the adjoining progress bar alone.
        let backing = self.page == Page::Results && cell == [39, 64, 28, 7];
        for j in y.floor() as usize..((y + h).ceil() as usize).min(rows) {
            for i in x.floor() as usize..((x + w).ceil() as usize).min(stride) {
                let mut alpha = 0.;
                let mut ink = 0.;
                for (dy, ay) in span(j as f32 - y, sy, sh) {
                    for (dx, ax) in span(i as f32 - x, sx, sw) {
                        let [l, _, _, a] = self.texels[(v + dy) * self.pitch + u + dx];
                        let coverage = ax * ay * (a as f32 / 255.);
                        alpha += coverage;
                        ink += coverage * (l as f32 / 255.);
                    }
                }
                if backing {
                    alpha = 1.;
                }
                let k = (j * stride + i) * 4;
                let dst = &mut data[k..k + 4];
                let opacity = alpha * g.tint[3] as f32;
                let behind = dst[3] as f32 * (1. - opacity / 255.);
                let out = opacity + behind;
                if out > 0. {
                    for c in 0..3 {
                        dst[c] = ((ink * g.tint[3] as f32 * g.tint[c] as f32
                            + behind * dst[c] as f32)
                            / out)
                            .round() as u8;
                    }
                    dst[3] = out.round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Face;
    use super::*;

    #[test]
    fn sharp_steps_at_integer_and_fractional_scales() {
        // Only the middle two texels belong to the glyph.
        let src = Source {
            page: Page::Gauge,
            pitch: 4,
            scale: 1,
            texels: Cow::Borrowed(&[[0; 4], [255; 4], [0, 0, 0, 255], [255; 4]]),
        };
        let render = |w: u32, x: f32| {
            let mut pixels = vec![0; 4 * w as usize];
            let g = Letter {
                lower: false,
                rect: [x, 0., w as f32, 1.],
                tint: [0, 255, 255, 255],
                face: Face::Caption,
                c: ' ',
            };
            src.paint(&mut pixels, w, &g, [0.; 2], [1, 0, 2, 1]);
            pixels
        };
        let cyan = [0, 255, 255, 255];
        let black = [0, 0, 0, 255];
        assert_eq!(render(4, 0.), [cyan, cyan, black, black].concat());
        // Equal halves of 0 and 255 land exactly between two byte values.
        let fractional = render(3, 0.);
        let half = fractional[5];
        assert!((127..=128).contains(&half));
        assert_eq!(fractional, [cyan, [0, half, half, 255], black].concat());
        assert_eq!(
            render(4, -0.5),
            [cyan, [0, 128, 128, 255], black, [0, 0, 0, 128]].concat()
        );
    }

    #[test]
    fn all_phase_cells_keep_their_source_rectangles_and_tint() {
        use super::super::{captions, status::Plate};
        let mut masks = Vec::new();
        remember(&mut masks, Page::Other, &[0; 128 * 128 * 2]);
        remember(&mut masks, Page::Gauge, &[0; 128 * 128 * 2]);
        assert!(masks.is_empty());
        for page in [Page::Moon, Page::Gauge] {
            let len = if page == Page::Moon {
                128 * 128 * 2
            } else {
                128 * 64 * 2
            };
            let raw: Vec<u8> = (0..len).map(|i| (i * 63) as u8).collect();
            remember(&mut masks, page, &raw);
            remember(&mut masks, page, &raw);
        }
        assert_eq!(masks.len(), 2);
        let mut cells = vec![
            (Page::Gauge, [39, 19, 34, 7]),
            (Page::Moon, [82, 1, 21, 7]),
            (Page::Moon, [82, 9, 21, 7]),
            (Page::Moon, [104, 1, 17, 7]),
            (Page::Moon, [104, 9, 22, 7]),
            (Page::Moon, [117, 17, 6, 7]),
        ];
        for i in 0..10 {
            cells.push((Page::Moon, [82 + i % 5 * 7, 17 + i / 5 * 8, 6, 7]));
        }
        for (p, cell) in cells {
            let mut tint = [255; 4];
            let l = captions::read(p, cell, false, &mut tint).unwrap();
            assert_eq!(l.plate, Plate::Tile(p, cell.map(|v| v as u8)));
            assert_eq!(tint, [255; 4]);
        }
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires DEMONICA_TEST_REDUX"]
fn original_grid_is_exact_including_the_outline() -> mido::Result<()> {
    use super::Face;
    use zakuro_fs::Title;
    let file = std::env::var_os("DEMONICA_TEST_REDUX").ok_or("Missing Redux image")?;
    let game = Title::load(std::path::Path::new(&file))?;
    for (name, page, fmt, cells) in [
        (
            "moon",
            Page::Moon,
            TextureFormat::Rgba4,
            &[
                [82, 1, 21, 7],
                [82, 9, 21, 7],
                [104, 1, 17, 7],
                [104, 9, 22, 7],
                [82, 17, 41, 15],
            ][..],
        ),
        (
            "search_gauge",
            Page::Gauge,
            TextureFormat::La8,
            &[[39, 19, 34, 7]][..],
        ),
    ] {
        let path = format!("Tex/stex/{name}/{name}001.cmp");
        let f = game.romfs.as_ref().unwrap().lookup(&path)?;
        let raw =
            crate::compression::unpack(game.read_romfs(&f, 0, f.data_size.try_into()?).unwrap())
                .unwrap();
        let mut masks = Vec::new();
        remember(&mut masks, page, &raw[128..]);
        for &[u, v, w, h] in cells {
            let pitch = u32::from(w) * 3;
            let g = Letter {
                lower: false,
                rect: [0., 0., pitch as f32, h as f32 * 3.],
                tint: [255; 4],
                face: Face::Caption,
                c: ' ',
            };
            let mut pixels = vec![0; pitch as usize * h as usize * 3 * 4];
            masks[0].paint(&mut pixels, pitch, &g, [0., 0.], [u, v, w, h]);
            for (i, p) in pixels.chunks_exact(4).enumerate() {
                let (x, y) = (i as u32 % pitch / 3, i as u32 / pitch / 3);
                let original = sample_texel(&raw[128..], fmt, 128, x + u as u32, y + v as u32);
                assert_eq!(p[3], original[3], "{name} alpha at {x},{y}");
                if p[3] != 0 {
                    assert_eq!(p, original, "{name} at {x},{y}");
                }
            }
        }
    }
    Ok(())
}
