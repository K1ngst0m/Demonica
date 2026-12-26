//! Dungeon projection and the fixed-size HUD drawn on top of it. Units are
//! those of the original LCD. The host always centres the 400 by 240 region.
use super::Vertex;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub dx: f32,
    pub dy: f32,
}

impl Viewport {
    pub fn fit((w, h): (u32, u32)) -> Self {
        if w == 0 || h == 0 {
            return Self::default();
        }
        let aspect = (w as f32 / h as f32).clamp(16. / 10., 21. / 9.);
        Self {
            dx: (120. * aspect - 200.).max(0.),
            dy: (200. / aspect - 120.).max(0.),
        }
    }
    pub fn rect(self) -> [f32; 4] {
        [-self.dx, -self.dy, 400. + 2. * self.dx, 240. + 2. * self.dy]
    }
    pub fn scale(self) -> (f32, f32) {
        (200. / (200. + self.dx), 120. / (120. + self.dy))
    }

    pub(super) fn hud(self, layer: i32, dim: u32, v: &mut [Vertex]) {
        let [x, y, ..] = v[0][0];
        let [r, b, ..] = v[3][0];
        let (kx, ky) = self.scale();
        // Full-screen shading and the continuous dark backgrounds reach
        // both edges. Name badges, portrait pieces and digits move together.
        if r - x >= 400. && b - y >= 240. {
            return;
        }
        let cx = (x + r) * 0.5;
        let mut anchor = 200.;
        let mut vertical = 120.;
        let mut span = r - x >= 400.;
        match layer {
            43 if y >= 175. => {
                vertical = 240.;
                if dim == 0x800040 {
                    if y >= 188. {
                        span = true;
                    } else {
                        anchor = 0.;
                    }
                } else {
                    anchor = 50. + 100. * (cx / 100.).floor().clamp(0., 3.);
                }
            }
            43 => {
                vertical = 0.;
                anchor = if cx < 200. { 0. } else { 400. };
            }
            41 => vertical = 0.,
            35..=37 => {
                vertical = 240.;
                if layer == 36 && x >= 350. {
                    anchor = 400.;
                }
            }
            _ => {}
        }
        // The left end of the speaker ribbon runs off the LCD, while
        // its pointed end must remain aligned with the speaker's name.
        let ribbon = layer == 37 && dim == 0x2000100 && x < 0. && r < 200.;
        for p in v {
            if !span && !(ribbon && p[0][0] < 0.) {
                p[0][0] = anchor + (p[0][0] - anchor) * kx;
            }
            p[0][1] = vertical + (p[0][1] - vertical) * ky;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_preserves_native_and_bounds_expansion() {
        for size in [(1200, 720), (0, 720), (1280, 0)] {
            assert_eq!(Viewport::fit(size), Viewport::default());
        }
        assert_eq!(Viewport::fit((1280, 800)).rect(), [0., -5., 400., 250.]);
        assert_eq!(Viewport::fit((800, 1280)), Viewport::fit((1280, 800)));
        assert_eq!(Viewport::fit((3840, 1080)), Viewport::fit((1680, 720)));
    }

    #[test]
    fn icons_keep_their_dimensions_after_projection_and_composition() {
        for size in [(1280, 800), (1280, 720), (1680, 720)] {
            let vp = Viewport::fit(size);
            let (kx, ky) = vp.scale();
            for (x, y) in [(350., 2.), (28., 205.), (123., 210.), (344., 202.)] {
                let mut v = [[[0.; 4]; 16]; 4];
                v[0][0] = [x, y, 0., 1.];
                v[3][0] = [x + 32., y + 20., 0., 1.];
                vp.hud(43, 0x800080, &mut v);
                let width = (v[3][0][0] - v[0][0][0]) / kx;
                let height = (v[3][0][1] - v[0][0][1]) / ky;
                assert!((width - 32.).abs() < 0.001 && (height - 20.).abs() < 0.001);
                if y < 10. {
                    assert!(((400. - v[0][0][0]) / kx - 50.).abs() < 0.001);
                } else {
                    assert!(((240. - v[0][0][1]) / ky - (240. - y)).abs() < 0.001);
                }
            }
        }
    }
}
