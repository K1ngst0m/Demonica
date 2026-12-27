//! Insets are backplates for groups of LCD crops. They share the same
//! logical geometry and z-order as drawing, recording and touch picking.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Grid,
    Dark,
    Team,
    Caption,
    Rail,
    Map,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Group {
    index: usize,
    rect: Rect,
    tone: Tone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    width: usize,
    height: usize,
    tone: Tone,
}

const INK: [u8; 3] = [1, 9, 23];
const ICE: [u8; 3] = [102, 211, 255];
const BLUE: [u8; 3] = [45, 147, 213];
// Enough resolution for the hairline and the bevel, independent of
// the console's render scale and the size of the desktop viewport.
const DENSITY: f32 = 3.;

#[derive(Default)]
pub(super) struct Cache {
    mesh: Vec<[u8; 3]>,
    textures: Vec<(Key, Screen)>,
    list_start: Option<u64>,
    previous: Option<u64>,
}

fn grid([r, g, b]: [u8; 3]) -> bool {
    (10..=28).contains(&r)
        && (50..=116).contains(&g)
        && (101..=225).contains(&b)
        && (5 * i16::from(r) - i16::from(g)).abs() <= 17
        && (2 * i16::from(g) - i16::from(b)).abs() <= 17
}

impl Cache {
    // The command menu has a clean 34-line gap. Cmdr Skill occupies the
    // left of it on the protagonist's second page, so validate every texel
    // and reject the entire sample on any glyph, highlight or scrollbar.
    fn sample(&mut self, g: &Grid<'_>) {
        if !self.mesh.is_empty() || !grid(g.rgb(0, 147)) || !grid(g.rgb(319, 180)) {
            return;
        }
        let mut tile = Vec::with_capacity(320 * 34);
        for y in 147..181 {
            for x in 0..320 {
                let rgb = g.rgb(x, y);
                if !grid(rgb) {
                    return;
                }
                tile.push(rgb);
            }
        }
        self.mesh = tile;
        self.textures.clear();
    }

    fn row(k: Key, y: usize) -> (usize, u32) {
        let v = (34 + 7 - ((k.height - y) * 100 / 186) % 34) % 34;
        let level = match k.tone {
            Tone::Grid => 100,
            Tone::Dark => 33,
            Tone::Team => {
                if y < 31 {
                    32
                } else {
                    16
                }
            }
            Tone::Caption => {
                if y + 65 < k.height {
                    100
                } else {
                    34
                }
            }
            Tone::Map | Tone::Rail => 22,
        };
        (v, level)
    }

    fn color(&self, x: usize, (v, level): (usize, u32)) -> [u8; 3] {
        let u = (x * 100 / 186) % 320;
        let rgb = self.mesh.get(320 * v + u).copied().unwrap_or_else(|| {
            // A fresh boot or a mid-list resume has no clean swatch yet.
            // Match the game's blue 16-unit cells without borrowing UI ink.
            let l = if u % 16 == 0 || v % 17 == 0 {
                78
            } else if (u / 16 + v / 17) % 2 == 0 {
                69
            } else {
                64
            };
            [l / 5, l, 2 * l]
        });
        std::array::from_fn(|c| {
            ((rgb[c] as u32 * level + INK[c] as u32 * (100 - level)) / 100) as u8
        })
    }

    // Only allocate on a change of panel geometry. A moving highlight,
    // live gauges and the game scene never enter these textures.
    fn texture(&mut self, k: Key) -> Screen {
        if let Some(i) = self.textures.iter().position(|(key, _)| *key == k) {
            let hit = self.textures.remove(i);
            let screen = hit.1.clone();
            self.textures.push(hit);
            return screen;
        }
        let px = self.raster(k, true);
        let (w, h) = (k.width, k.height);
        let screen = (Arc::new(px), w as u32, h as u32);
        if self.textures.len() >= 12 {
            self.textures.remove(0);
        }
        self.textures.push((k, screen.clone()));
        screen
    }

    fn raster(&self, k: Key, reuse: bool) -> Vec<u8> {
        let (w, h) = (k.width, k.height);
        let mut px = vec![0; w * h * 4];
        // The bevel ends five pixels from each straight edge and the
        // chamfers end within 22 pixels of the sides. In the interior
        // only the swatch row and its shade can change. Reuse those
        // pixels even on the first frame of a new panel size.
        let mut rows = [None; 34];
        for y in 0..h {
            if reuse && k.tone == Tone::Rail && y > 14 {
                break;
            }
            let row = Self::row(k, y);
            let mut interior = 0..0;
            if reuse && k.tone != Tone::Rail && w > 44 && y.min(h - 1 - y) >= 5 {
                let (v, level) = row;
                if k.tone == Tone::Map && y.min(h - 1 - y) > 8 {
                    // The map is transparent inside its frame.
                    interior = 22..w - 22;
                } else if let Some((_, src)) = rows[v].filter(|&(shade, _)| shade == level) {
                    interior = 22..w - 22;
                    let start = (src * w + interior.start) * 4;
                    px.copy_within(
                        start..start + interior.len() * 4,
                        (y * w + interior.start) * 4,
                    );
                } else {
                    rows[v] = Some((level, y));
                }
            }
            for x in (0..interior.start).chain(interior.end..w) {
                let (l, t, r, b) = (x as i32, y as i32, (w - 1 - x) as i32, (h - 1 - y) as i32);
                let (dist, glint) = if k.tone == Tone::Rail {
                    let u = l.min(r);
                    if u < 2 || t > 14 {
                        continue;
                    }
                    ((t - (13 - u).max(2)).abs(), true)
                } else {
                    let diag = (l + t).min(r + b) - 15;
                    if diag < 0 {
                        continue;
                    }
                    let d = l.min(r).min(t).min(b).min((7 * diag + 3) / 10);
                    (
                        d,
                        (l < 64 && t < 28 && (l <= 3 || t <= 3 || l + t <= 20))
                            || (r < 61 && b < 28 && (r <= 3 || b <= 3 || r + b <= 20)),
                    )
                };
                let rgb = match dist {
                    1..=3 if glint => ICE,
                    2 => BLUE,
                    0..=4 => INK,
                    _ if k.tone == Tone::Rail => continue,
                    _ if k.tone == Tone::Map && l.min(r).min(t).min(b) > 8 => continue,
                    _ => self.color(x, row),
                };
                let i = (y * w + x) * 4;
                px[i..i + 3].copy_from_slice(&rgb);
                px[i + 3] = 255;
            }
        }
        px
    }

    // Reveal just the current list, growing away from the fixed lower
    // caption. Clip input with the visible artwork. A mid-list resume
    // must show the whole selection immediately.
    fn reveal_list(&mut self, p: &mut Layout, frame: u64) {
        let continuous = self
            .previous
            .replace(frame)
            .is_some_and(|last| frame >= last && frame - last <= 1);
        let Some(group) = p
            .groups
            .last_mut()
            .filter(|group| group.tone == Tone::Caption)
        else {
            self.list_start = None;
            return;
        };
        if !continuous {
            self.list_start = Some(frame.saturating_sub(4));
            return;
        }
        let age = frame.saturating_sub(*self.list_start.get_or_insert(frame));
        if age >= 4 {
            return;
        }
        let delta = (group.rect[3] - 55.).max(0.) * ((4 - age) as f32 / 5.).powi(2);
        if delta <= 0. {
            return;
        }
        group.rect[1] += delta;
        group.rect[3] -= delta;
        let edge = group.rect[1] + 3.;
        let mut i = group.index;
        while i < p.parts.len() {
            let part = &mut p.parts[i];
            let cut = edge - part.dest[1];
            if cut >= part.dest[3] {
                p.parts.remove(i);
                continue;
            }
            if cut > 0. {
                let src = cut * part.source[3] / part.dest[3];
                part.source[1] += src;
                part.source[3] -= src;
                part.dest[1] += cut;
                part.dest[3] -= cut;
            }
            i += 1;
        }
    }

    pub(super) fn apply(&mut self, p: &mut Layout, g: &Grid<'_>, style: Style, frame: u64) {
        if style != Style::Immersive {
            return;
        }
        if (p.page == "battle" && p.commands.is_some() && g.actor().is_none()) || p.page == "title"
        {
            self.sample(g);
        }
        self.reveal_list(p, frame);
        p.surround_crops();
        // Insert from the back so that the original part indices stay valid.
        p.groups.sort_by_key(|group| group.index);
        for group in p.groups.drain(..).rev() {
            let [_, _, w, h] = group.rect;
            let key = Key {
                width: (w * DENSITY).round() as usize,
                height: (h * DENSITY).round() as usize,
                tone: group.tone,
            };
            let i = p.rims.len();
            p.rims.push(self.texture(key));
            p.parts.insert(
                group.index,
                Part {
                    rim: Some(i),
                    lower: true,
                    order: false,
                    ink: false,
                    active: false,
                    alpha: 255,
                    source: [0., 0., key.width as f32, key.height as f32],
                    dest: group.rect,
                },
            );
        }
    }
}
impl Layout {
    pub(super) fn surround(&mut self, index: usize, rect: Rect, tone: Tone) {
        self.groups.push(Group { index, rect, tone });
    }

    // Fit a whole logical block as a unit. A docked edge gives up a small
    // inset inside its own footprint so it cannot encroach on an adjacent
    // price, HP total or readable column. Keep native source rects intact.
    fn block(&mut self, range: std::ops::Range<usize>, tone: Tone) {
        if range.is_empty() {
            return;
        }
        let (mut x, mut y, mut r, mut b) = (400f32, 240f32, 0f32, 0f32);
        for p in &self.parts[range.clone()] {
            let [dx, dy, w, h] = p.dest;
            x = x.min(dx);
            y = y.min(dy);
            r = r.max(dx + w);
            b = b.max(dy + h);
        }
        let (w, h) = (r - x, b - y);
        if w < 12. || h < 8. {
            return;
        }
        // A native full-height sheet already reaches both screen edges.
        // Add side trim in the gutters without moving a single touch target.
        if h >= 239.99 {
            let l = (x - 3.).max(0.);
            self.surround(range.start, [l, 0., (r + 3.).min(400.) - l, 240.], tone);
            return;
        }
        let pad = if h < 22. { 2.5 } else { 3. };
        let left = (x - pad).max(0.);
        let top = (y - pad).max(0.);
        let width = (r + pad).min(400.) - left;
        let height = (b + pad).min(240.) - top;
        let scale = ((width - 2. * pad) / w)
            .min((height - 2. * pad) / h)
            .min(1.);
        if scale < 1. {
            // Shift a short bar intact if a uniform inset would make the
            // lettering smaller than the original one-line abbreviation.
            let scale = scale.max(0.95);
            let ox = (x + (w - w * scale) * 0.5).clamp(pad, 400. - pad - w * scale);
            let oy = (y + (h - h * scale) * 0.5).clamp(pad, 240. - pad - h * scale);
            for p in &mut self.parts[range.clone()] {
                let [a, b, c, d] = p.dest;
                p.dest = [
                    ox + (a - x) * scale,
                    oy + (b - y) * scale,
                    c * scale,
                    d * scale,
                ];
            }
            self.surround(
                range.start,
                [
                    ox - pad,
                    oy - pad,
                    w * scale + pad * 2.,
                    h * scale + pad * 2.,
                ],
                tone,
            );
        } else {
            self.surround(range.start, [left, top, width, height], tone);
        }
    }

    fn surround_crops(&mut self) {
        let n = self.parts.len();
        if n < 2 {
            return;
        }
        // Decorative backdrops span the viewport and complete dialogue
        // rings already carry their own trim. Only group cut LCD artwork.
        let Some(i) = self
            .parts
            .iter()
            .position(|p| p.lower && p.dest != TOP && p.source[2] > 8.)
        else {
            return;
        };
        match self.page {
            "action" => {
                let x = self.parts[i].dest[0] - 8.;
                self.surround(
                    i,
                    [x, self.parts[i].dest[1] - 3.4, 400. - 2. * x, 5.],
                    Tone::Rail,
                );
            }
            "field" | "field-message" => self.block(i..n, Tone::Map),
            "map" | "map-select" | "legend" | "files" | "name" | "dossier" | "apps" | "mission"
            | "notice" | "outcome" | "analysis" => self.block(i..n, Tone::Dark),
            "mission-log" | "mission-transition" => self.block(i..n, Tone::Dark),
            "documents" => {
                let end = self.parts[i..]
                    .iter()
                    .position(|p| !p.lower)
                    .map_or(n, |v| i + v);
                self.block(i..end, Tone::Dark);
            }
            "mission-menu" | "title" | "difficulty" => self.block(i..n, Tone::Grid),
            "fusion" | "destination" | "disembark" => {
                for j in i..n {
                    if self.parts[j].source[2] >= 80. && self.parts[j].source[1] < 218. {
                        self.block(j..j + 1, Tone::Dark);
                    }
                }
            }
            "tutorial" | "panorama" => self.block(i..n, Tone::Dark),
            "condition" => self.block(i + 1..n, Tone::Dark),
            "battle" | "deck" if self.reserve_picker && n >= i + 2 => {
                // Keep the vertical party, stock and two-line description
                // distinct. The empty slots in Team are selectable.
                let heading = if self.page == "deck" { 2 } else { 0 };
                self.block(i + heading..n - 2, Tone::Team);
                self.block(n - 2..n - 1, Tone::Dark);
                self.block(n - 1..n, Tone::Dark);
            }
            "deck" | "deck-transition"
                if self
                    .parts
                    .get(1)
                    .is_some_and(|p| p.dest == [0., 50., 400., 190.]) =>
            {
                let keys = self
                    .parts
                    .iter()
                    .position(|p| p.source[1] == 100.)
                    .unwrap_or(n);
                self.block(i + 1..keys, Tone::Team);
                self.block(keys..n, Tone::Dark);
            }
            "deck" => self.block(i..n, Tone::Dark),
            "list" | "fusion-list" if self.partners.is_some() => {
                let split = i + self.parts[i..]
                    .iter()
                    .take_while(|p| p.dest[0] >= 190.)
                    .count();
                self.block(split..n, Tone::Dark);
                self.block(i..split, Tone::Dark);
            }
            "list" | "fusion-list"
                if self.row_list.is_some_and(|r| {
                    matches!(
                        r.column,
                        ListColumn::Source | ListColumn::Parent | ListColumn::Destination
                    )
                }) =>
            {
                // The description sits below the last interactive row.
                let end = self
                    .parts
                    .iter()
                    .rposition(|p| p.lower && p.source[1] == 188.)
                    .unwrap_or(n);
                let start = self
                    .parts
                    .iter()
                    .rposition(|p| p.source[1] == 12. && p.source[2] == 320.)
                    .unwrap_or(i);
                self.block(start..end, Tone::Dark);
                self.block(end..n, Tone::Dark);
            }
            "list" | "fusion-list" => {
                // Shop captions can be wider than the price table. Do not
                // box the shopkeeper into the empty corner between the two.
                if n > i + 1
                    && self.parts[n - 1].dest[2] > self.parts[i].dest[2] + 10.
                    && self.parts[n - 1].dest[3] < 24.
                {
                    self.block(i..n - 1, Tone::Grid);
                    self.block(n - 1..n, Tone::Dark);
                } else {
                    self.block(i..n, Tone::Dark);
                }
            }
            "choice" | "file-confirm" | "field-choice" => {
                for j in i..n {
                    let p = self.parts[j];
                    if p.lower && !p.active && !p.order && p.source[2] >= 70. {
                        self.block(j..j + 1, Tone::Dark);
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_panel_rows_match_the_full_bevel_and_live_swatch() {
        let mut cache = Cache::default();
        for sampled in [false, true] {
            if sampled {
                cache.mesh = (0..320 * 34)
                    .map(|i| [i as u8, (i / 320) as u8, (i >> 8) as u8])
                    .collect();
            }
            for tone in [
                Tone::Grid,
                Tone::Dark,
                Tone::Team,
                Tone::Caption,
                Tone::Map,
                Tone::Rail,
            ] {
                for (width, height) in [(9, 3), (44, 15), (45, 65), (273, 159), (968, 593)] {
                    let k = Key {
                        width,
                        height,
                        tone,
                    };
                    assert!(
                        cache.raster(k, true) == cache.raster(k, false),
                        "{k:?}, sampled {sampled}"
                    );
                }
            }
        }
    }

    #[test]
    fn reject_ink_before_caching_a_command_swatch() {
        for k in [1usize, 2] {
            let mut pixels = [17, 79, 148, 255].repeat(320 * 240 * k * k);
            let i = ((160 * k + k / 2) * 320 * k + 182 * k + k / 2) * 4;
            let mut cache = Cache::default();
            let key = Key {
                width: 170,
                height: 48,
                tone: Tone::Grid,
            };
            let first = cache.texture(key);
            for ink in [[255, 255, 255], [12, 175, 211], [2, 7, 15]] {
                pixels[i..i + 3].copy_from_slice(&ink);
                let bad = (Arc::new(pixels.clone()), 320 * k as u32, 240 * k as u32);
                cache.sample(&Grid(&bad));
                assert!(cache.mesh.is_empty());
                assert!(Arc::ptr_eq(&first.0, &cache.texture(key).0));
            }
            pixels[i..i + 3].copy_from_slice(&[17, 79, 148]);
            let clean = (Arc::new(pixels), 320 * k as u32, 240 * k as u32);
            cache.sample(&Grid(&clean));
            let plate = cache.texture(key);
            assert!(!Arc::ptr_eq(&plate.0, &first.0));
            assert!(Arc::ptr_eq(&plate.0, &cache.texture(key).0));
            let center = 4 * (24 * 170 + 80);
            assert_eq!(&plate.0[center..center + 4], &[17, 79, 148, 255]);
            assert_eq!(plate.0[3], 0);
            assert_eq!(
                cache
                    .texture(Key {
                        tone: Tone::Map,
                        ..key
                    })
                    .0[center + 3],
                0
            );
        }
    }

    #[test]
    fn list_expands_upward_with_no_hidden_hits_and_no_replay_on_resume() {
        let mut cache = Cache::default();
        let list = || {
            let mut p = Layout::empty("battle");
            p.surround(0, [190., 150., 202., 85.], Tone::Caption);
            p.add(true, [0., 96., 310., 90.], 193., 153., 0.62);
            p.add(true, [0., 188., 310., 30.], 193., 213., 0.62);
            p
        };
        cache.reveal_list(&mut Layout::empty("battle"), 99);
        let mut y = 200.;
        for f in 100..=104 {
            let mut p = list();
            cache.reveal_list(&mut p, f);
            let [_, top, _, h] = p.groups[0].rect;
            assert!(top < y && (top + h - 235.).abs() < 0.001);
            assert_eq!(p.touch(198., 215.), Some((8, 191)));
            assert_eq!(p.touch(198., 154.).is_some(), f == 104);
            y = top;
        }
        let mut resumed = list();
        cache.reveal_list(&mut resumed, 501);
        assert_eq!(resumed.parts[0].dest[1], 153.);
    }
}
