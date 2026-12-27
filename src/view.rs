//! Compose native pixels from the two LCDs. Source and destination rectangles
//! use the game's coordinates. Drawing and touch picking use the same plan.
use crate::field::{Hud, Minimap, Style, FIELD_W, SOURCE_W};
use std::sync::Arc;
use zakuro_core::Screen;

mod action;
mod choices;
mod combat;
mod fusion;
pub(crate) mod motion;
mod orders;
mod panel;
use panel::Tone;
mod partners;
mod reserve;
mod targets;
pub use partners::Partners;
pub use reserve::ReserveGrid;
pub use targets::Targets;
#[derive(Debug, Copy, Clone)]
pub struct ChoiceRows {
    pub first: i32,
    pub focus: i32,
    pub last: i32,
}
impl ChoiceRows {
    fn on_ring(self, x: f32, y: f32) -> bool {
        (x - 22.).hypot(y - self.focus as f32) < 18.6
    }
    pub fn row(self, y: u16) -> Option<i32> {
        // The selected band owns its bottom edge as well as its top.
        if (i32::from(y) - self.focus).abs() <= 10 {
            return Some(self.focus);
        }
        let c = self.first + (i32::from(y) + 10 - self.first).div_euclid(20) * 20;
        (self.first..=self.last).contains(&c).then_some(c)
    }
}
mod sheets;
pub use sheets::{CommandGrid, FileList, ListColumn, PageFlow, RowList};
pub type Rect = [f32; 4];
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub rim: Option<usize>,
    pub lower: bool,
    pub order: bool,
    // Window glyphs decorate the part immediately below them. A bevel,
    // inactive card or modal shade still blocks hits on older controls.
    pub ink: bool,
    pub source: Rect,
    pub dest: Rect,
    pub alpha: u8,
    pub active: bool,
}
pub struct Layout {
    action_slots: u8,
    pub rims: Vec<Screen>,
    groups: Vec<panel::Group>,
    pub orders: Option<Screen>,
    pub(crate) order_text: crate::field::ink::Strips,
    painted: Option<Screen>,
    pub choices: Option<ChoiceRows>,
    pub commands: Option<CommandGrid>,
    pub partners: Option<Partners>,
    pub targets: Option<Targets>,
    pub file_list: Option<FileList>,
    pub row_list: Option<RowList>,
    pub key_strip: Option<[bool; 6]>,
    pub reserve_picker: bool,
    pub reserve_grid: Option<ReserveGrid>,
    pub page: &'static str,
    pub map_back: bool,
    pub scroll_hint: bool,
    pub parts: Vec<Part>,
}
pub const NEXT_ONLY: [bool; 6] = [false, false, false, false, false, true];
pub const TOP: Rect = [0., 0., 400., 240.];
pub const LOWER: Rect = [0., 0., 320., 240.];

struct Grid<'a>(&'a Screen);
fn part_alpha(p: &Layout, u: f32, v: f32) -> u8 {
    if let Some((buf, width, height)) = &p.painted {
        let k = height / 240;
        let i = ((v * k as f32) as usize * *width as usize + (u * k as f32) as usize) * 4;
        return buf.get(i + 3).copied().unwrap_or(0);
    }
    255
}
impl Grid<'_> {
    fn rgb(&self, x: usize, y: usize) -> [u8; 3] {
        let (rgba, w, h) = self.0;
        let k = *h as usize / 240;
        let at = ((y * k + k / 2) * *w as usize + x * k + k / 2) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2]]
    }
    fn bright(&self, x: usize, y: usize) -> bool {
        let [r, g, b] = self.rgb(x, y);
        r > 115 && g > 140 && b > 145
    }
    fn count(&self, x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> usize {
        y.step_by(2)
            .map(|j| x.clone().step_by(2).filter(|&i| self.bright(i, j)).count())
            .sum()
    }
    // The anniversary print fades from black to white and back. Its paper
    // crosses the menu, battle and choice thresholds during the same shot.
    fn anniversary(&self) -> Option<u8> {
        let [paper, g, b] = self.rgb(0, 0);
        if paper == 0 || paper != g || paper != b {
            return None;
        }
        let margin = [
            (319, 0),
            (0, 239),
            (319, 239),
            (40, 100),
            (270, 130),
            (160, 182),
        ];
        let ink = [(94, 38), (220, 56), (90, 128), (160, 100)];
        (margin.iter().all(|&(x, y)| self.rgb(x, y) == [paper; 3])
            && ink.iter().all(|&(x, y)| self.rgb(x, y)[0] < paper / 4 + 1))
        .then_some(paper)
    }
    fn title(&self) -> bool {
        // The three title entries have centred lettering. The rest of the
        // middle band is the blue grid, including when the cursor moves.
        (52..70).any(|y| (110..210).filter(|&x| self.rgb(x, y)[1] > 150).count() > 7)
            && (81..100).any(|y| (108..210).filter(|&x| self.rgb(x, y)[1] > 150).count() > 7)
            && (110..127).any(|y| (130..190).filter(|&x| self.rgb(x, y)[1] > 150).count() > 3)
            && self.count(4..84, 35..149) < 40
            && self.count(241..309, 40..152) < 40
    }
    fn entry(&self) -> bool {
        // Five columns of keys in each of three banks.
        [9, 37, 121, 163, 224, 260, 301]
            .iter()
            .filter(|&&x| {
                [47, 67, 87, 107, 127, 147]
                    .iter()
                    .filter(|&&y| self.bright(x, y))
                    .count()
                    >= 4
            })
            .count()
            >= 5
            && self.count(25..295, 185..202) > 350
    }
    fn battle(&self) -> bool {
        self.playback() || !self.seam() && self.rgb(2, 2)[2] > 115 && self.roster()
    }
}

impl Layout {
    fn empty(page: &'static str) -> Self {
        Self {
            page,
            map_back: false,
            scroll_hint: false,
            action_slots: 0,
            rims: Vec::new(),
            groups: Vec::new(),
            painted: None,
            orders: None,
            order_text: Default::default(),
            choices: None,
            commands: None,
            partners: None,
            targets: None,
            file_list: None,
            row_list: None,
            key_strip: None,
            reserve_picker: false,
            reserve_grid: None,
            parts: Vec::with_capacity(6),
        }
    }
    pub fn hold_menu(&self) -> bool {
        matches!(self.page, "mission-transition" | "camp-transition") && self.parts.is_empty()
    }
    pub fn new(bottom: &Screen, dual: bool, peek: bool, hud: Hud, expand: bool) -> Self {
        let mut plan = Self::empty("scene");
        if peek {
            plan.page = "touch";
            plan.add(true, LOWER, 40., 0., 1.);
        } else if dual {
            plan.pair()
        } else if hud.whiteout {
            plan.add(false, TOP, 0., 0., 1.);
        } else if let Some(paper) = Grid(bottom).anniversary() {
            plan.splash(bottom, paper);
        } else if hud.panorama {
            // Every scrolling name reaches the top LCD. Keep the lower
            // scenery out of menu detection, including during dialogue.
            plan.page = "panorama";
            plan.add(false, TOP, 0., 0., 1.);
            if hud.credit_footer {
                plan.badge([0., 210., 320., 30.], 40., 210., 1.);
            }
        } else if hud.tutorial && !Grid(bottom).panel() {
            plan.scroll_hint = hud.scroll_hint;
            if plan.documents(&Grid(bottom)) {
                return plan;
            }
            plan.page = "tutorial";
            // Multi-page lessons use the last line for the Y + D-pad hint.
            // Reserve space for both the hint and the active keys.
            let scale = if hud.scroll_hint { 220. / 240. } else { 1. };
            plan.add(false, TOP, 200. * (1. - scale), 0., scale);
            // The bottom LCD keeps the previous list under Hide/End/Next.
            // Only its key strip accepts lower-screen input.
            // Before the difficulty panel opens, Hide is the only lit
            // label. Do not flash a detached strip over the empty backdrop.
            if Grid(bottom).strip_keys() != [false, true, false, false, false, false] {
                plan.add(true, [0., 220., 320., 20.], 40., 220., 1.);
            }
        } else {
            let g = Grid(bottom);
            if hud.map && g.map_select() {
                // FIELD is also the embarkation list. While the dungeon map
                // is underneath, its entire overlay belongs to the map.
                plan.page = "map-select";
                plan.expanded_map(hud.style);
                if g.disembark() && g.strip_key(212) && g.strip_key(265) {
                    plan.choices = g.field_rows();
                }
            } else if g.map() || (hud.map && hud.search && hud.scanning) {
                // Phase Shifter can dim the grid below the colour threshold.
                // A live map quad distinguishes it from a fusion reveal.
                plan.field(&g, hud, expand);
            } else {
                plan.arrange(g, hud);
                if plan.reserve_picker {
                    plan.reserve_grid = Grid(bottom).reserve_grid(plan.page == "battle");
                } else if matches!(plan.page, "battle" | "target") {
                    plan.battle_input(&Grid(bottom));
                }
            }
            if hud.tutorial_exit && plan.page == "dossier" {
                plan.page = "message";
                plan.parts.clear();
                plan.add(false, TOP, 0., 0., 1.);
            }
        }
        plan
    }
    fn add(&mut self, lower: bool, source: Rect, x: f32, y: f32, scale: f32) {
        self.parts.push(Part {
            rim: None,
            lower,
            order: false,
            ink: false,
            source,
            alpha: 255,
            active: lower,
            dest: [x, y, source[2] * scale, source[3] * scale],
        })
    }
    fn splash(&mut self, bottom: &Screen, paper: u8) {
        self.page = "splash";
        // Keep both marks on the same black field. Use the fading ink as
        // a light-on-dark print without introducing a second white screen.
        let mut print = bottom.clone();
        for px in Arc::make_mut(&mut print.0).chunks_exact_mut(4) {
            let ink = paper.saturating_sub(px[0]);
            px.copy_from_slice(&[ink, ink, ink, 255]);
        }
        self.painted = Some(print);
        self.add(false, [0., 56., 400., 120.], 0., 0., 1.);
        self.add(true, [64., 0., 192., 240.], 152., 111., 0.5);
        self.parts.last_mut().unwrap().active = false;
    }
    fn pair(&mut self) {
        self.page = "pair";
        let scale = 400. / 720.;
        self.add(false, TOP, 0., (240. - 240. * scale) / 2., scale);
        self.add(true, LOWER, 400. * scale, (240. - 240. * scale) / 2., scale)
    }
    fn arrange(&mut self, g: Grid<'_>, hud: Hud) {
        // Upper screen texture/layer pair disambiguates the fusion program
        // from a white flash, an idle lower grid and command transitions.
        if hud.cards.entering && hud.search && hud.action_members == 0 && !hud.dialogue {
            self.add(false, TOP, 0., 0., 1.);
        } else if hud.action_members != 0
            && hud.search
            && !hud.dialogue
            // Only the protagonist can TALK. A demon's Co-Op flash can
            // briefly turn the empty first command into a white bubble.
            && (hud.cards.actor & !1 != 0 || !g.talking())
        {
            // A full-screen hit flash can pass both the name keyboard
            // and the magenta result header probes on the lower LCD.
            self.page = "action";
            self.add(false, TOP, 0., 0., 1.);
            self.vitals(hud.action_members);
        } else if hud.scanning && hud.search && !hud.party {
            if g.rgb(0, 0)[0] > 45 || g.idle() {
                self.add(false, TOP, 0., 0., 1.);
            } else if (89..130).any(|y| g.rgb(151, y)[1] > 132) && g.rgb(12, 3)[1] < 125 {
                self.page = "outcome";
                self.add(false, TOP, 0., 0., 1.);
                self.add(true, [65., 92., 190., 40.], 5., 40., 0.8);
            } else {
                self.program(&g)
            }
        } else if g.panel() {
            self.page = "choice";
            self.add(false, TOP, 0., 0., 1.);
            self.choices(&g, hud);
        } else if g.paper_edge() {
            self.add(false, TOP, 0., 0., 1.);
        } else if (hud.dialogue || g.talking()) && g.playback() {
            self.page = "negotiation";
            self.add(false, TOP, 0., 0., 1.);
        } else if (g.rgb(0, 0) == [72, 152, 255] || g.rgb(2, 14) == [72, 152, 255])
            && g.rgb(2, 93)[2] < 205
        {
            self.sheet(&g, hud);
        } else if g.entry() {
            self.type_name()
        } else if g.rgb(0, 0) == [135; 3] {
            self.notice(&g)
        } else if g.idle() {
            self.add(false, TOP, 0., 0., 1.);
        } else if let Some(list) = g.camp_list(hud) {
            // The scrolling password heading also crosses the magenta
            // battle analysis probe while registering an ally.
            self.camp(&g, list, hud)
        } else if hud.rewards.showing || g.tag(167) {
            self.results(&g, hud)
        } else if g.battle() {
            // An empty position clears the upper stat bars and disables
            // Profile/Skill. The lower cursor and stock arrows remain live.
            if (hud.stats && g.reserve_rows() != 0)
                || (g.stock_track() && g.reserve_grid(true).is_some())
            {
                self.reserves(&g, hud.style, true)
            } else {
                self.battle(&g, hud.dialogue, hud.target_edges)
            }
        } else if let Some(list) = g.sort_list(hud) {
            self.sort_menu(&g, list)
        } else if g.disembark() {
            self.disembark(&g)
        } else if let Some((list, keys)) = g.app_list(hud) {
            self.apps(list, keys)
        } else if g.title() {
            self.start()
        } else if g.rgb(2, 14) == [152, 144, 152] {
            self.parents(&g, hud)
        } else if g.seam() || g.rgb(5, 10) == [23, 48, 80] || g.rgb(2, 14)[0] > 115 {
            self.sheet(&g, hud)
        } else {
            self.notice(&g)
        }
    }
    // The two arrowheads are on the upper LCD, beside the text. Keep
    // the document index and the key strip out of its wheel area.
    pub fn article_scroll(&self, x: f32, y: f32, wheel: i32) -> i32 {
        if !self.scroll_hint {
            return 0;
        }
        let Some(part) = self.parts.iter().find(|p| {
            !p.lower
                && (p.source == TOP || p.source == Self::MISSION_BODY || p.source == Self::BRIEFING)
        }) else {
            return 0;
        };
        let [dx, dy, w, h] = part.dest;
        if !(dx..dx + w).contains(&x) || !(dy..dy + h).contains(&y) {
            return 0;
        }
        let [sx, sy, sw, sh] = part.source;
        let (u, v) = (sx + (x - dx) * sw / w, sy + (y - dy) * sh / h);
        if wheel != 0 {
            return wheel.signum();
        }
        match (u as u16, v as u16) {
            (386.., 25..=35) if part.source == TOP => 1,
            (386.., 79..=89) if part.source != TOP => 1,
            (386.., 212..=222) => -1,
            _ => 0,
        }
    }
    fn hit_layers(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().rev().filter(|part| !part.ink)
    }
    pub fn on_sheet(&self, x: f32, y: f32) -> bool {
        self.hit_layers()
            .find(|part| {
                let [l, t, w, h] = part.dest;
                (l..l + w).contains(&x) && (t..t + h).contains(&y)
            })
            .is_some_and(|p| !p.lower && p.source == TOP)
    }
    pub fn touch(&self, x: f32, y: f32) -> Option<(u16, u16)> {
        for Part {
            active,
            source: [sx, sy, sw, sh],
            dest: [dx, dy, dw, dh],
            ..
        } in self.hit_layers()
        {
            let (u, v) = ((x - dx) / dw, (y - dy) / dh);
            if (0.0..1.).contains(&u) && (0.0..1.).contains(&v) {
                if !active {
                    return None;
                }
                let (x, y) = (sx + u * sw, sy + v * sh);
                let alpha = part_alpha(self, x, y);
                if alpha < 90 {
                    return None;
                }
                // Tabs have separate hit boxes. Adjacent guest rows share
                // a pixel at the selected band's bottom edge.
                if self.page == "difficulty"
                    || (self.page == "mission-log" && *sw == 305. && *sh == 18.)
                {
                    return Some((x as u16, (sy + sh / 2.) as u16));
                }
                // The SELECT ring overlaps the adjacent answer. Only the
                // opaque cursor pixels belong to the current row, not the
                // translucent row background visible through its corners.
                if let Some(rows) = self.choices.filter(|r| alpha == 255 && r.on_ring(x, y)) {
                    return Some((x as u16, rows.focus as u16));
                }
                return Some((x as u16, y as u16));
            }
        }
        None
    }
    pub fn surface<'a>(&'a self, bottom: &'a Screen) -> &'a Screen {
        self.painted.as_ref().unwrap_or(bottom)
    }
    pub fn translucent(&self, p: &Part) -> bool {
        p.rim.is_some() || self.painted.is_some() && p.lower || self.page == "action" && p.order
    }
    pub fn inset(&self, x: f32, y: f32) -> bool {
        self.page == "field"
            && self.parts.iter().any(|p| {
                let [l, t, w, h] = p.dest;
                p.lower
                    && p.rim.is_none()
                    && w <= 116.
                    && (l..l + w).contains(&x)
                    && (t..t + h).contains(&y)
            })
    }
    pub fn snapshot(&self, top: &Screen, bottom: &Screen, size: (u32, u32)) -> Screen {
        let bottom = self.surface(bottom);
        let (w, h) = (size.0 as usize, size.1 as usize);
        let mut pixels = vec![0; w * h * 4];
        for p in pixels.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        for part in &self.parts {
            let (source, width, height) = if let Some(i) = part.rim {
                &self.rims[i]
            } else if part.order {
                self.orders.as_ref().unwrap()
            } else if part.lower {
                bottom
            } else {
                top
            };
            let k = if part.rim.is_some() {
                1.
            } else if part.order {
                *width as f32 / 320.
            } else {
                *height as f32 / 240.
            };
            let [x, y, dw, dh] = part.dest.map(|v| v * 3.);
            let dx = x + (w as f32 - 1200.) * 0.5;
            let dy = y + (h as f32 - 720.) * 0.5;
            let [sx, sy, sw, sh] = part.source.map(|v| v * k);
            let x0 = dx.round() as usize;
            let x1 = w.min((dx + dw).round() as usize);
            let y0 = dy.round() as usize;
            let y1 = h.min((dy + dh).round() as usize);
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            if [dx, dy, dw, dh] == [0., 0., w as f32, h as f32]
                && part.source == TOP
                && *width == w as u32
                && *height == h as u32
                && part.alpha == 255
            {
                pixels.copy_from_slice(source);
                continue;
            }
            // Match SDL's linear filtering when shrinking both LCDs. Sample
            // at pixel centres so a slow pan does not skip thin grid lines.
            let axis = |i: usize, d: f32, extent: f32, s: f32, size: f32, limit: u32| {
                let u =
                    (s + (i as f32 + 0.5 - d) * size / extent - 0.5).clamp(0., (limit - 1) as f32);
                let a = u as usize;
                (
                    a,
                    (a + 1).min(limit as usize - 1),
                    ((u - a as f32) * 256.).round() as u32,
                )
            };
            let cols: Vec<_> = (x0..x1).map(|x| axis(x, dx, dw, sx, sw, *width)).collect();
            let alpha = part.alpha as u32;
            for y in y0..y1 {
                let (r0, r1, fy) = axis(y, dy, dh, sy, sh, *height);
                let rows =
                    |r: usize| &source[4 * r * *width as usize..4 * (r + 1) * *width as usize];
                let (a, b) = (rows(r0), rows(r1));
                let out = &mut pixels[(y * w + x0) * 4..(y * w + x1) * 4];
                for (dst, &(l, r, fx)) in out.as_chunks_mut::<4>().0.iter_mut().zip(&cols) {
                    let sample = |c: usize| {
                        let mix = |row: &[u8]| {
                            row[l * 4 + c] as u32 * (256 - fx) + row[r * 4 + c] as u32 * fx
                        };
                        (mix(a) * (256 - fy) + mix(b) * fy + 32768) >> 16
                    };
                    let alpha = if self.translucent(part) {
                        alpha * sample(3) / 255
                    } else {
                        alpha
                    };
                    for (c, channel) in dst[..3].iter_mut().enumerate() {
                        let color = sample(c);
                        *channel =
                            ((color * alpha + *channel as u32 * (255 - alpha) + 127) / 255) as u8;
                    }
                }
            }
        }
        (Arc::new(pixels), w as u32, h as u32)
    }
}

impl Grid<'_> {
    fn map(&self) -> bool {
        // The blue seams above and below the map survive panning, layer
        // changes and the dim sheet behind a scanner or terminal.
        // Compare the title plate with the gutter just outside it. The
        // PHASE button fills the rest of the left margin once unlocked.
        [8, 115, 210, 285].into_iter().all(|x| {
            let a = self.rgb(x, 16);
            let b = self.rgb(x, 17);
            let c = self.rgb(x, 219);
            b[2] > 45
                && b[2] > a[2]
                && b[1] > a[1]
                && b[2] > b[1]
                && c[2] > c[1]
                && b[2] as u16 * 3 > b[1] as u16 * 4
        }) && self.rgb(68, 6)[0] > self.rgb(63, 6)[0].saturating_add(5)
    }
    fn map_select(&self) -> bool {
        // MAP SELECT fades from blue to the red CLOSE frame. The edge
        // opposite the touch ripple survives even the first blend step.
        [1, 14].into_iter().all(|y| {
            let [r, g, b] = self.rgb(315, y);
            r > 95 && g < 145 && b > 75
        })
    }
    fn map_back(&self) -> bool {
        // While browsing away from the player the game replaces both
        // STEP labels with dashes and gives B and A identical BACK labels.
        [22, 32, 42, 75, 85, 95]
            .into_iter()
            .all(|x| self.rgb(x, 230)[1] < 90 && self.rgb(x, 227)[1] > 160)
            && (225..235).all(|y| (231..261).all(|x| self.rgb(x, y) == self.rgb(x + 53, y)))
    }
    fn legend(&self) -> bool {
        // The CLOSE badge slides in from the left. Its two long red edges
        // distinguish it from an enemy marker panned through this corner.
        let mut span = 0;
        (0..106).any(|x| {
            if [25, 38].into_iter().all(|y| {
                let [r, g, b] = self.rgb(x, y);
                r > 160 && g < 110 && b < 120
            }) {
                span += 1;
            } else {
                span = 0;
            }
            span >= 16
        })
    }
}
impl Layout {
    fn field(&mut self, g: &Grid<'_>, hud: Hud, expand: bool) {
        let panel = g.panel();
        let muted = g.rgb(115, 17)[2] < 175;
        let legend = hud.legend || g.legend();
        let nav = hud.style == Style::Navigation && hud.party && !hud.scanning && !panel;
        let browsing = hud.party && g.map_back();
        self.page = "field";
        if nav {
            self.navigation();
        } else {
            self.add(false, TOP, 0., 0., 1.);
        }
        if panel {
            self.page = "field-choice";
            self.choices(g, hud);
        } else if hud.scanning || muted {
            self.page = "scan";
        } else if (expand || legend) && !hud.dialogue {
            self.page = if legend { "legend" } else { "map" };
            self.expanded_map(hud.style);
        } else if !nav && (hud.party || hud.dialogue) {
            if hud.dialogue {
                self.page = "field-message";
            }
            // On close, the lower LCD can still show a different floor
            // until the game finishes recentering. Never use it as a locator.
            if hud.style != Style::Immersive || !browsing {
                self.compass(hud.style, hud.minimap, hud.dialogue);
            }
        }
        self.map_back = matches!(self.page, "field" | "map") && browsing;
    }
    fn expanded_map(&mut self, style: Style) {
        self.parts.clear();
        self.add(false, TOP, 0., 0., 1.);
        self.parts[0].alpha = 40;
        if style == Style::Immersive {
            // Dash, Menu and Confirm belong to the walking HUD. Keep
            // the legend, floor controls and map grid at the same scale.
            let k = 240. / 218.;
            self.add(true, [0., 0., 320., 218.], 200. - 160. * k, 0., k);
        } else {
            self.add(true, LOWER, 40., 0., 1.);
        }
    }
    fn navigation(&mut self) {
        // A continuous perspective view. Keep each team slot as one complete
        // piece, laid out in reading order below the full explored map.
        let k = 240. / 198.;
        self.add(
            false,
            [200. - SOURCE_W * 0.5, 0., SOURCE_W, 198.],
            0.,
            0.,
            k,
        );
        let x = FIELD_W;
        let w = 400. - x;
        self.add(true, [60., 0., 200., 18.], x, 0., w / 200.);
        let map_h = 200. * w / 320.;
        self.add(true, [0., 18., 320., 200.], x, 18. * w / 200., w / 320.);
        let y = 18. * w / 200. + map_h;
        for i in 0..2 {
            self.add(
                false,
                [i as f32 * 200., 198., 200., 42.],
                x,
                y + i as f32 * 42. * w / 200.,
                w / 200.,
            );
            self.add(
                true,
                [i as f32 * 160., 218., 160., 22.],
                x,
                240. - (2 - i) as f32 * 22. * w / 160. - 0.25,
                w / 160.,
            );
        }
    }
    fn compass(&mut self, style: Style, minimap: Minimap, locked: bool) {
        if style == Style::Immersive && minimap == Minimap::Off {
            return;
        }
        let (x, y, w, opacity) = match style {
            Style::Immersive => (5., 55., 88., 185),
            Style::Visor => (296., 73., 104., 225),
            // Leave the entire app list clear above the inset, even while
            // Forma Search is flashing during the analysis message.
            Style::Navigation => (284., 72., 116., 230),
        };
        let h = w * 18. / 184.;
        self.add(true, [68., 0., 184., 18.], x, y, w / 184.);
        self.parts.last_mut().unwrap().active = false;
        // Redux centres the party on the 11 px grid. Include both outer
        // grid lines for 15 × 9 cells and keep the original floor banner.
        // The edge buttons only work on the expanded map in immersive mode.
        let nearby = style == Style::Immersive && minimap == Minimap::Nearby;
        let area = if nearby {
            [77., 70., 166., 100.]
        } else {
            [0., 18., 320., 202.]
        };
        self.add(true, area, x, y + h, w / area[2]);
        let part = self.parts.last_mut().unwrap();
        part.alpha = if nearby { 225 } else { opacity };
        part.active = !locked && style != Style::Immersive;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boss_whiteout_suppresses_a_fading_grid_but_not_inspection() {
        let mut hud = Hud::default();
        hud.search = true;
        hud.whiteout = true;
        for shade in [28, 124, 180, 232, 255] {
            let grid = (Arc::new(vec![shade; 320 * 240 * 4]), 320, 240);
            let plan = Layout::new(&grid, false, false, hud, false);
            assert_eq!(plan.page, "scene");
            assert_eq!(plan.parts.len(), 1);
            assert!(!plan.parts[0].lower);
            assert_eq!(plan.touch(90., 100.), None);
            assert_eq!(Layout::new(&grid, true, false, hud, false).page, "pair");
            assert_eq!(Layout::new(&grid, false, true, hud, false).page, "touch");
        }
    }

    #[test]
    fn logo_fade_never_becomes_a_menu_or_accepts_touch() {
        for shade in [1, 52, 101, 144, 169, 255] {
            let mut lcd = vec![shade; 320 * 240 * 4];
            for y in 20..160 {
                lcd[(y * 320 + 88) * 4..(y * 320 + 232) * 4].fill(0);
            }
            let lower = (Arc::new(lcd), 320, 240);
            let plan = Layout::new(&lower, false, false, Hud::default(), false);
            assert_eq!(plan.page, "splash");
            assert_eq!(plan.touch(200., 155.), None);
            assert_eq!(
                Layout::new(&lower, true, false, Hud::default(), false).page,
                "pair"
            );
        }
    }

    #[test]
    fn tutorial_keeps_only_the_touch_strip() {
        for k in [1, 2] {
            let lower = (
                Arc::new(vec![0; 320 * 240 * k * k * 4]),
                320 * k as u32,
                240 * k as u32,
            );
            let mut hud = Hud::default();
            hud.tutorial = true;
            let modal = Layout::new(&lower, false, false, hud, false);
            assert_eq!(modal.page, "tutorial");
            assert_eq!(modal.parts[0].dest, TOP);
            assert_eq!(modal.touch(245., 130.), None);
            assert_eq!(modal.touch(210., 219.), None);
            for x in [80, 239, 291] {
                assert_eq!(modal.touch(x as f32 + 40., 230.), Some((x, 230)));
            }
            assert_eq!(Layout::new(&lower, true, false, hud, false).page, "pair");
            assert_eq!(Layout::new(&lower, false, true, hud, false).page, "touch");
            hud.scroll_hint = true;
            let scroll = Layout::new(&lower, false, false, hud, false);
            assert_eq!(modal.article_scroll(120., 60., 1), 0);
            assert_eq!(scroll.article_scroll(377., 28., 0), 1);
            assert_eq!(scroll.article_scroll(377., 198., 0), -1);
            assert_eq!(scroll.article_scroll(377., 135., 0), 0);
            assert_eq!(scroll.article_scroll(120., 60., -1), -1);
            assert_eq!(scroll.article_scroll(120., 230., 1), 0);
            assert_eq!(scroll.parts[0].source, TOP);
            assert_eq!(scroll.parts[0].dest[3], scroll.parts[1].dest[1]);
            assert_eq!(scroll.touch(332., 230.), Some((292, 230)));
        }
    }
    fn plan() -> Layout {
        Layout {
            page: "field",
            map_back: false,
            scroll_hint: false,
            action_slots: 0,
            rims: Vec::new(),
            groups: Vec::new(),
            painted: None,
            orders: None,
            order_text: Default::default(),
            choices: None,
            commands: None,
            partners: None,
            targets: None,
            file_list: None,
            row_list: None,
            key_strip: None,
            reserve_picker: false,
            reserve_grid: None,
            parts: vec![],
        }
    }
    #[test]
    fn tab_gap_never_holds_a_shrunken_viewport_or_stale_hits() {
        let bottom = (Arc::new(vec![0u8; 320 * 240 * 4]), 320, 240);
        let mut flow = PageFlow::default();
        let mut initial = plan();
        initial.page = "dossier";
        initial.add(false, TOP, 0., 36., 0.5);
        initial.add(true, LOWER, 200., 36., 0.5);
        flow.advance(&mut initial, &bottom, 99, Hud::default());
        assert!(initial.touch(202., 40.).is_some());
        for tick in 100..114 {
            let mut next = plan();
            next.page = if tick < 106 { "scene" } else { "choice" };
            next.add(false, TOP, 0., 0., 1.);
            flow.advance(&mut next, &bottom, tick, Hud::default());

            assert_eq!(next.touch(202., 40.), None);
            assert_eq!(next.parts.last().unwrap().dest, TOP);
        }
        // A sparse capture outside the transition must stand on its own.
        let mut later = plan();
        later.page = "scene";
        later.add(false, TOP, 0., 0., 1.);
        flow.advance(&mut later, &bottom, 300, Hud::default());
        assert_eq!(later.parts[0].dest, TOP);
    }

    #[test]
    fn touch_targets_follow_map_crops_and_exclude_the_party() {
        for style in [Style::Immersive, Style::Navigation, Style::Visor] {
            let mut layout = plan();
            if style == Style::Navigation {
                layout.navigation()
            } else {
                layout.compass(style, Minimap::Overview, false)
            }
            let grid = layout
                .parts
                .iter()
                .find(|p| p.lower && p.source[1] == 18.)
                .unwrap();
            let [x, y, w, h] = grid.dest;
            for (u, v) in [(11, 190), (160, 120), (292, 197), (305, 117)] {
                let dx = x + (u as f32 + 0.5) * w / 320.;
                let dy = y + (v as f32 + 0.5 - 18.) * h / grid.source[3];
                if style == Style::Immersive {
                    assert!(layout.inset(dx, dy));
                    assert!(layout.touch(dx, dy).is_none());
                } else {
                    assert_eq!(layout.touch(dx, dy), Some((u, v)));
                }
            }
            if style == Style::Navigation {
                assert_eq!(layout.touch(280., 143.), None);
                assert_eq!(layout.touch(280., 178.), None);
                assert!(layout.touch(265., 200.).is_some());
                assert!(layout.touch(385., 230.).is_some());
            }
            let mut locked = plan();
            locked.compass(style, Minimap::Nearby, true);
            assert!(locked.parts.iter().all(|p| !p.active));
        }
    }

    #[test]
    fn reward_transitions_release_the_old_skill_table_and_hits() {
        let bottom = (Arc::new(vec![0; 320 * 240 * 4]), 320, 240);
        let mut pages = PageFlow::default();
        for (i, state) in ["analysis", "list", "message", "list", "scene", "list"]
            .into_iter()
            .enumerate()
        {
            let mut p = plan();
            p.page = state;
            p.add(false, TOP, 0., 0., 1.);
            if state == "list" {
                p.add(true, LOWER, 0., 0., 1.);
            }
            pages.advance(&mut p, &bottom, i as u64, Hud::default());
            if i == 5 {
                assert_eq!(p.touch(10., 10.), Some((10, 10)));
            } else {
                assert_eq!(p.parts.len(), 1);
                assert_eq!(p.parts[0].dest, TOP);
                assert_eq!(p.touch(10., 10.), None);
            }
        }
    }

    #[test]
    fn phase_shifter_uses_the_full_choice_on_a_dimmed_map() {
        let mut rgba = vec![0u8; 320 * 240 * 4];
        for y in 40..146 {
            if !(73..94).contains(&y) {
                rgba[y * 1280..(y + 1) * 1280].fill(230);
            }
        }
        let lower = (Arc::new(rgba), 320, 240);
        let mut hud = Hud::default();
        hud.scanning = true;
        hud.search = true;
        hud.map = true;
        hud.dialogue = true;
        assert!(!Grid(&lower).map());
        let choice = Layout::new(&lower, false, false, hud, true);
        assert_eq!(choice.page, "field-choice");
        assert_eq!(choice.choices.unwrap().focus, 83);
        assert!(choice.touch(68., 98.).is_some());
        assert_eq!(choice.touch(240., 98.), None);
        let mut next = lower.clone();
        Arc::make_mut(&mut next.0).fill(0);
        let scan = Layout::new(&next, false, false, hud, false);
        assert_eq!(scan.page, "scan");
        assert!(scan.choices.is_none());
        assert_eq!(scan.touch(68., 98.), None);
    }

    #[test]
    fn phase_button_does_not_turn_the_field_into_a_touch_sheet() {
        let mut rgba = vec![0u8; 320 * 240 * 4];
        for x in [8, 115, 210, 285] {
            for (y, blue) in [(16, 160), (17, 255), (219, 160)] {
                let green = if y == 17 { 152 } else { 95 };
                rgba[(320 * y + x) * 4..][..3].copy_from_slice(&[45, green, blue]);
            }
        }
        for (x, red) in [(21, 161), (63, 7), (68, 55)] {
            rgba[(320 * 6 + x) * 4] = red;
        }
        let lower = (Arc::new(rgba), 320, 240);
        let mut hud = Hud::default();
        hud.map = true;
        hud.party = true;
        hud.search = true;
        hud.prompt = true;
        let walk = Layout::new(&lower, false, false, hud, false);
        assert_eq!(walk.page, "field");
        assert!(walk.inset(30., 80.));
        assert_eq!(walk.touch(344., 152.), None);
        assert_eq!(walk.touch(200., 174.), None);
        let open = Layout::new(&lower, false, false, hud, true);
        assert_eq!(open.page, "map");
        assert_eq!(open.touch(359., 168.), Some((304, 152)));
        for mode in Minimap::CHOICES {
            hud.minimap = mode;
            let plan = Layout::new(&lower, false, false, hud, false);
            let show = mode != Minimap::Off;
            assert_eq!(plan.inset(30., 60.), show);
            assert_eq!(plan.inset(30., 80.), show);
            assert_eq!(plan.touch(30., 80.), None);
            if mode == Minimap::Nearby {
                assert!(plan
                    .parts
                    .iter()
                    .any(|p| p.lower && p.source == [77., 70., 166., 100.]));
            }
            let expanded = Layout::new(&lower, false, false, hud, true);
            assert_eq!(expanded.page, "map");
            assert_eq!(expanded.touch(359., 168.), Some((304, 152)));
        }
        hud.minimap = Minimap::Nearby;
        hud.dialogue = true;
        let message = Layout::new(&lower, false, false, hud, true);
        assert_eq!(message.page, "field-message");
        assert!(!message.inset(30., 80.));
        assert_eq!(message.touch(359., 168.), None);
    }

    #[test]
    fn sector_list_keeps_the_map_geometry_through_both_fades() {
        let mut screen = (Arc::new(vec![0u8; 320 * 240 * 4]), 320, 240);
        let mut hud = Hud::default();
        hud.map = true;
        for (color, visible) in [
            ([72, 152, 255], false),
            ([116, 132, 217], true),
            ([251, 69, 103], true),
            ([161, 111, 179], true),
            ([72, 152, 255], false),
            ([230, 230, 230], false),
        ] {
            for y in [1, 14] {
                Arc::make_mut(&mut screen.0)[(y * 320 + 315) * 4..][..3].copy_from_slice(&color);
            }
            assert_eq!(Grid(&screen).map_select(), visible);
            if visible {
                let page = Layout::new(&screen, false, false, hud, true);
                assert_eq!(page.page, "map-select");
                assert_eq!(page.touch(359., 168.), Some((304, 152)));
                assert!(page.choices.is_none());
            }
        }
    }

    #[test]
    fn browsing_requires_both_disabled_steps_and_matching_back_labels() {
        let mut bottom = (Arc::new(vec![0u8; 320 * 240 * 4]), 320, 240);
        let green = |x: usize, y: usize| (320 * y + x) * 4 + 1;
        assert!(!Grid(&bottom).map_back());
        for x in [22, 32, 42, 75, 85, 95] {
            Arc::make_mut(&mut bottom.0)[green(x, 227)] = 255;
        }
        assert!(Grid(&bottom).map_back());
        Arc::make_mut(&mut bottom.0)[green(241, 229)] = 150;
        assert!(!Grid(&bottom).map_back());
        Arc::make_mut(&mut bottom.0)[green(294, 229)] = 150;
        assert!(Grid(&bottom).map_back());
        Arc::make_mut(&mut bottom.0)[green(75, 230)] = 229;
        assert!(!Grid(&bottom).map_back());
    }

    #[test]
    fn enemy_marker_does_not_open_the_legend() {
        let mut pixels = vec![0; 320 * 240 * 4];
        for y in [30, 31, 33] {
            for x in 90..98 {
                pixels[(320 * y + x) * 4..][..3].copy_from_slice(&[211, 15, 24]);
            }
        }
        let mut lower = (Arc::new(pixels), 320, 240);
        assert!(!Grid(&lower).legend());
        // During entry the badge is visible before reaching its final x.
        for y in [25, 38] {
            for x in 32..69 {
                Arc::make_mut(&mut lower.0)[(320 * y + x) * 4..][..3]
                    .copy_from_slice(&[251, 69, 103]);
            }
        }
        assert!(Grid(&lower).legend());
    }

    #[test]
    fn modal_pages_take_pointer_focus_from_the_map() {
        let mut rgba = vec![0u8; 320 * 240 * 4];
        for x in [8, 115, 210, 285] {
            rgba[(320 * 17 + x) * 4..][..4].copy_from_slice(&[18, 80, 224, 255]);
            rgba[(320 * 219 + x) * 4..][..4].copy_from_slice(&[15, 40, 205, 255]);
        }
        rgba[(320 * 6 + 68) * 4] = 40;
        let mut bottom = (Arc::new(rgba), 320, 240);
        let mut hud = Hud::default();
        let immersive = Layout::new(&bottom, false, false, hud, true);
        let k = 240. / 218.;
        for (x, y) in [(11, 190), (100, 33), (305, 117), (318, 217)] {
            assert_eq!(
                immersive.touch(200. + (x as f32 - 159.5) * k, (y as f32 + 0.5) * k),
                Some((x, y))
            );
        }
        assert_eq!(immersive.touch(50., 240.), None);
        hud.style = Style::Visor;
        hud.party = true;
        let open = Layout::new(&bottom, false, false, hud, true);
        assert_eq!(open.page, "map");
        assert_eq!(open.touch(51., 190.), Some((11, 190)));
        assert_eq!(open.touch(20., 190.), None);
        hud.scanning = true;
        let scan = Layout::new(&bottom, false, false, hud, true);
        assert_eq!(scan.page, "scan");
        assert_eq!(scan.touch(51., 190.), None);
        hud.scanning = false;
        for y in 40..146 {
            if !(82..104).contains(&y) {
                Arc::make_mut(&mut bottom.0)[y * 1280..(y + 1) * 1280].fill(255);
            }
        }
        let menu = Layout::new(&bottom, false, false, hud, true);
        assert_eq!(menu.page, "field-choice");
        assert_eq!(menu.touch(350., 110.), None);
        assert!(menu.touch(52., 96.).is_some());
    }
}
