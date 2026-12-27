//! Redux field presentation. Mido gives us the ephemeral PICA vertices, including
//! the actual glyphs, UVs, tints, gauges and animated effects. Never change guest
//! vertex buffers. Coordinates below are in the title's 400 x 240 design space.
mod cards;
pub mod hits;
pub mod ink;
mod lettering;
pub mod motion;
mod rewards;
mod viewport;
use std::{cell::Cell, str::FromStr};
pub use viewport::Viewport;
use zakuro_gpu::{
    registers::*,
    shader::{ShaderUnit, Vec4},
    Gpu,
};

#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum Style {
    #[default]
    Immersive,
    Navigation,
    Visor,
}
impl FromStr for Style {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "immersive" => Ok(Self::Immersive),
            "navigation" => Ok(Self::Navigation),
            "visor" => Ok(Self::Visor),
            _ => Err("Use --layout immersive, navigation or visor"),
        }
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Minimap {
    #[default]
    Nearby,
    Overview,
    Off,
}

impl Minimap {
    pub const CHOICES: [Self; 3] = [Self::Nearby, Self::Overview, Self::Off];

    pub fn key(self) -> &'static str {
        match self {
            Self::Nearby => "nearby",
            Self::Overview => "overview",
            Self::Off => "off",
        }
    }
}

impl FromStr for Minimap {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::CHOICES
            .into_iter()
            .find(|m| m.key() == s)
            .ok_or("Use nearby, overview or off for the minimap")
    }
}

#[derive(Default, Clone, Copy, Debug)]
pub struct Hud {
    pub minimap: Minimap,
    pub viewport: Viewport,
    pub style: Style,
    pub(crate) rewards: rewards::Rewards,
    pub search: bool,
    pub party: bool,
    pub(crate) whiteout: bool,
    labels: [u8; 4],
    prior_labels: [u8; 4],
    pub action_members: u8,
    pub(crate) cards: cards::Cards,
    pub scanning: bool,
    pub prompt: bool,
    pub dialogue: bool,
    pub stats: bool,
    pub mission: bool,
    pub(crate) mission_rows: bool,
    pub tutorial: bool,
    pub scroll_hint: bool,
    pub tutorial_exit: bool,
    pub level_up: bool,
    pub skill_panel: bool,
    pub equipment: bool,
    pub map: bool,
    map_buttons: bool,
    pub choice_ends: [u16; 9],
    pub target_edges: [u16; 2],
    pub legend: bool,
    pub panorama: bool,
    pub credit_footer: bool,
    panorama_texture: u32,
    pen: Option<lettering::Pen>,
    ink: bool,
    readback: bool,
    hd_titles: bool,
    config: bool,
    source_sheet: bool,
    inheritance: bool,
    journal_heading: bool,
    fusion_moon: bool,
    seen: bool,
    docked: bool,
    pub(crate) lab_header_or_shade: bool,
}

thread_local! {
    static BATCH: Cell<Hud> = Cell::new(Hud::default());
    static REQUEST: Cell<Viewport> = Cell::new(Viewport::default());
}

#[derive(Default)]
pub struct Field {
    pub visible: Hud,
    pub map_buttons: bool,
    pub hits: hits::Hits,
    pub ink: ink::Ink,
    pending: Option<Hud>,
    address: u32,
    lab_return: u8,
}

impl Field {
    pub fn begin(
        &mut self,
        gpu: &mut Gpu,
        style: Style,
        hd_labels: bool,
        ink: bool,
        titles: bool,
        viewport: Viewport,
    ) {
        self.hits.begin();
        self.ink.begin();
        motion::begin(gpu);
        let viewport = if style == Style::Immersive {
            viewport
        } else {
            Viewport::default()
        };
        REQUEST.set(viewport);
        let previous = self.pending.unwrap_or(self.visible);
        let docked = style == Style::Navigation && previous.party && !previous.scanning;
        BATCH.set(Hud {
            style,
            rewards: previous.rewards.next(),
            prior_labels: previous.labels,
            hd_titles: titles,
            map_buttons: self.map_buttons,
            readback: !gpu.shows_directly(),
            ink: ink && style == Style::Immersive,
            pen: (hd_labels && style == Style::Immersive).then(lettering::Pen::default),
            docked,
            ..Default::default()
        });
        gpu.immediate_transform = Some((1., quad));
        gpu.draw_uniforms = (docked || viewport != Viewport::default()).then_some(lens);
    }
    pub fn finish(&mut self, address: u32) {
        self.submit(address, BATCH.get());
    }
    // Redux rotates three framebuffers. The title presents the previous draw
    // on a swap, and can leave it on screen across several CPU ticks.
    fn submit(&mut self, address: u32, batch: Hud) {
        if self.address != address {
            self.address = address;
            if let Some(mut ready) = self.pending.take() {
                // Closing the Lab lesson briefly restores Back/Confirm while
                // the price plate slides in, before the document notice owns
                // the keys. Count actual presentations, not host redraws.
                if ready.tutorial {
                    // The lower key strip trails the six upper swaps by
                    // one additional presentation on the way out.
                    self.lab_return = 7;
                } else if ready.lab_header_or_shade && self.lab_return > 0 {
                    ready.tutorial_exit = true;
                    self.lab_return -= 1;
                } else {
                    // Holding Hide removes both frames and the shade.
                    self.lab_return = 0;
                }
                self.hits.present();
                self.ink.present(ready.readback);
                self.visible = ready
            }
        }
        if batch.seen {
            self.hits.submit();
            self.ink.submit();
            self.pending = Some(batch)
        }
    }
}

// Redux writes the view matrix separately from the tilted projection. Change
// the focal lengths independently to compensate for the final LCD rectangle.
fn lens(r: &[u32], vs: &ShaderUnit) -> Option<[(usize, Vec4); 2]> {
    if r[REG_FRAMEBUFFER_DIMENSIONS] != TOP
        || vs.program.get(vs.entry_point as usize) != Some(&0x900088ac)
    {
        return None;
    }
    let u = &vs.float_uniforms;
    if (u[86][1] - 3.2607).abs() > 0.001 || (u[87][0] + 1.9565).abs() > 0.001 || u[89][2] != -1. {
        return None;
    }
    let mut y = u[86];
    let mut x = u[87];
    // Only signal the presentation of an expanded LCD when this draw
    // actually used the dungeon camera. The next swap may be a menu.
    let viewport = REQUEST.get();
    let mut batch = BATCH.get();
    batch.viewport = viewport;
    BATCH.set(batch);
    let (kx, ky) = if batch.docked {
        (0.77, 0.77)
    } else {
        viewport.scale()
    };
    y[1] *= ky;
    x[0] *= kx;
    Some([(86, y), (87, x)])
}

const TOP: u32 = 0x118f1e0;
const BOTTOM: u32 = 0x113f0f0;
type Vertex = [Vec4; 16];
pub const FIELD_W: f32 = 230.;
pub const SOURCE_W: f32 = FIELD_W * 198. / 240.;
fn place(v: &mut [Vertex], ox: f32, oy: f32, x: f32, y: f32, k: f32) {
    for p in v {
        p[0][0] = x + (p[0][0] - ox) * k;
        p[0][1] = y + (p[0][1] - oy) * k;
    }
}
// Keep the selection glow inside its own cell before rasterization.
// Cropping the composited LCD would lose the descenders in the preceding
// title. Both the pulse and its base use the same three-slice plate.
fn journal_row(layer: i32, dim: u32, v: &mut [Vertex]) {
    let [x, y, ..] = v[0][0];
    let [r, b, ..] = v[3][0];
    let selected = layer == 154;
    if !matches!(layer, 154 | 155) || !(17.0..187.).contains(&y) {
        return;
    }
    if selected && dim == 0x1000100 && b - y == 30. && matches!(x, 0. | 20. | 288.) {
        for p in v {
            p[0][1] = y + 5. + (p[0][1] - y) * 0.8;
        }
    } else if dim == 0x1000100 && x == -1. && r == 35. && b - y == 14. {
        // NEW and INFO sit on top of the quest icon in the original.
        for p in v {
            p[0][0] += 1.;
            if selected {
                p[0][1] += 6.;
            }
        }
    } else if matches!((layer, dim), (155, 0x4000100) | (154, 0x1000040))
        && (30.0..255.).contains(&x)
    {
        // The focused row uses larger glyphs and starts further left.
        let start = if selected { 30. } else { 34. };
        for p in v {
            p[0][0] = 39. + (p[0][0] - start) * (252. - 39.) / (252. - start);
            if selected {
                p[0][1] += 1.;
            }
        }
    } else if selected && dim == 0x1000100 && x == 255. && r == 303. {
        for p in v {
            p[0][1] += 2.;
        }
    }
}

// Keep the original 42-unit strip. The game paints a translucent cap
// on top of the face after drawing the name bar behind it. Remove only
// that cap. Use the previous full line to fit long labels to the left.
fn field_card(state: &mut Hud, dim: u32, [x, y, r, b]: [f32; 4], v: &mut [Vertex]) {
    if dim == 0x800080
        && x % 100. == 61.
        && [y, r - x, b] == [201., 36., 211.]
        && v[0][1][..3] == [0.; 3]
    {
        for p in v {
            p[1][3] = 0.;
        }
    } else if dim == 0x800400 && y == 199. && b == 210. && (0. ..400.).contains(&x) {
        let slot = x as usize / 100;
        let origin = slot as f32 * 100. + 4.;
        state.labels[slot] = state.labels[slot].max((r - origin).ceil() as u8);
        let width = state.prior_labels[slot];
        if width > 55 {
            for p in v {
                p[0][0] = origin + (p[0][0] - origin) * (55. / f32::from(width));
            }
        }
    }
}

fn quad(_: f32, r: &[u32], vs: &ShaderUnit, v: &mut [Vertex]) {
    if v.len() != 4 || vs.program.get(vs.entry_point as usize) != Some(&0x90000006) {
        return;
    }
    let [x, y, z, _] = v[0][0];
    let [right, bottom, ..] = v[3][0];
    let layer = (z * 256.).round() as i32;
    let dim = r[REG_TEXTURE0_DIMENSIONS];
    let mut state = BATCH.get();
    // The credits roll and ending illustrations span both LCDs. The
    // game draws the same full-sized tiles on two different layers.
    let tile = matches!(dim, 0x2000200 | 0x2000400 | 0x4000200)
        && right - x == (dim >> 16) as f32
        && bottom - y == (dim & 0xffff) as f32;
    match r[REG_FRAMEBUFFER_DIMENSIONS] {
        BOTTOM => {
            if state.style == Style::Immersive && matches!(layer, 41 | 243) {
                state.cards.record(layer, dim, v);
            }
            // The four HP rails are 79px apart. Only the long action
            // cards draw them at y=33, and empty columns have no rail.
            if layer == 243 && dim == 0x800080 && [y, right - x, bottom] == [33., 38., 39.] {
                if let Some(i) = [4., 83., 162., 241.].iter().position(|u| *u == x) {
                    state.action_members |= 1 << i;
                }
            }
            if state.ink
                && layer == 155
                && dim == 0x800040
                && [x, y, right, bottom] == [128., 0., 192., 10.]
                && v[0][2][1] == 54. / 64.
            {
                state.config = true;
            }
            if state.mission && state.style == Style::Immersive {
                // The OBJECTIVE header distinguishes the journal from a
                // document, a notice or the mission menu behind a prompt.
                if layer == 155 && dim == 0x1000100 && [x, y, right, bottom] == [34., 12., 88., 22.]
                {
                    state.mission_rows = true;
                } else if state.mission_rows {
                    journal_row(layer, dim, v);
                    if state.ink
                        && matches!(layer, 154 | 155)
                        && ((30. ..255.).contains(&x)
                            || (state.hd_titles && x == 255. && right == 303.))
                        && (17. ..186.).contains(&y)
                    {
                        ink::record(true, r, v);
                    }
                }
            }
            if layer == 45
                && dim == 0x4000100
                && r[REG_TEXTURE0_FORMAT] == 11
                && matches!(y, 189. | 203.)
            {
                if let Some(pen) = &mut state.pen {
                    pen.label(v, 16., 304.);
                }
            }
            if state.ink
                && dim == 0x4000100
                && ((layer == 45 && matches!(y, 189. | 203.) && (16. ..304.).contains(&x))
                    || (state.config && layer == 155 && y >= 20. && bottom <= 188.)
                    // In the equipment table the name column ends before
                    // the numeric deltas, hit count and affinity marks.
                    || (state.equipment && layer == 155 && (34. ..155.).contains(&x)
                        && (27. ..188.).contains(&y) && (y-27.)%18.==0.))
            {
                ink::record(true, r, v);
            }
            // The fixed ingredient now lives with the profile. Omit the
            // split plus signs and the detached halves of background equals
            // signs, retaining the active pair's complete equals sign.
            if state.style == Style::Immersive
                && state.stats
                && dim == 0x1000080
                && r[REG_TEXTURE0_FORMAT] == 5
                && [right - x, bottom - y] == [14., 14.]
                && v[0][2][1] == 98. / 128.
                && ((matches!(layer, 232 | 233 | 245) && x == 94. && v[0][2][0] == 42. / 256.)
                    || (layer == 245 && x == 196. && v[0][2][0] == 58. / 256.))
            {
                for p in v.iter_mut() {
                    p[1][3] = 0.;
                }
            }
            // Keep the automap itself, including the changing tiles under
            // each touch target. Drop both the icon and its shadow.
            if state.map
                && !state.map_buttons
                && state.style == Style::Immersive
                && layer == 243
                && dim == 0x1000100
                && r[REG_TEXTURE0_FORMAT] == 5
                && [right - x, bottom - y] == [28., 28.]
                && matches!((x, y), (291., 72. | 106. | 140.) | (1., 174.))
            {
                for p in v.iter_mut() {
                    p[1][3] = 0.;
                }
            }
            if state.ink {
                let name = layer == 54 && y == 105. && (74. ..222.).contains(&x);
                if state.search && dim == 0x4000100 && r[REG_TEXTURE0_FORMAT] == 11 {
                    if name {
                        state.target_edges[0] = state.target_edges[0].max(right.ceil() as u16);
                    } else if layer == 45 && matches!(y, 189. | 203.) {
                        state.target_edges[1] = state.target_edges[1].max(right.ceil() as u16);
                    }
                }
                let choice = layer == 35
                    && dim == 0x1000040
                    && r[REG_TEXTURE0_FORMAT] == 11
                    && x >= 49.
                    && (44. ..=124.).contains(&y)
                    && (y - 44.) % 10. == 0.;
                if choice && v[0][1][3] > 0. && x < right {
                    // Menu width and row count used to come from the ink
                    // on the lower LCD. Retain the extents for hit testing.
                    let end = &mut state.choice_ends[(y as usize - 44) / 10];
                    *end = (*end).max(right.ceil() as u16);
                }
                // Skill tables, battle actions and demon sources use the
                // same face but the highlighted row is on a separate page.
                let list = r[REG_TEXTURE0_FORMAT] == 11
                    && ((matches!(layer, 155 | 250 | 252)
                        && dim == 0x4000100
                        && !state.config
                        && !state.equipment
                        && x >= 30.
                        && (27. ..=171.).contains(&y)
                        && (y - 27.) % 18. == 0.
                        && (state.search || matches!(layer, 250 | 252) || x >= 62.))
                        || (matches!(layer, 155 | 240 | 242)
                            && dim == 0x1000040
                            && x >= 26.
                            && (23. ..=167.).contains(&y)
                            && (y - 23.) % 18. == 0.));
                // Both columns share this header, including when the
                // raised row moves from a parent to an empty slot.
                if layer == 254
                    && dim == 0x1000080
                    && [x, y, right, bottom] == [26., 61., 126., 71.]
                    && v[0][2][..2] == [156. / 256., 30. / 128.]
                {
                    state.inheritance = true;
                }
                let inherited = state.inheritance
                    && match dim {
                        0x4000100 => {
                            matches!(layer, 233 | 243 | 236 | 246) && (79. ..=171.).contains(&y)
                        }
                        0x800400 => layer == 243 && y == 27.,
                        0x400020 => state.hd_titles && matches!(layer, 236 | 244 | 246),
                        0x1000080 => {
                            state.hd_titles && matches!(layer, 235 | 238 | 245 | 248 | 254)
                        }
                        _ => false,
                    };
                let heading = state.hd_titles
                    && matches!(
                        (layer, dim),
                        (36, 0x2000100)
                            | (37, 0x1000100)
                            | (155, 0x800040 | 0x1000080)
                            | (235 | 252, 0x1000100)
                            | (55 | 219 | 229 | 230 | 231, 0x1000080)
                            | (232, 0x1000080)
                            | (223 | 234, 0x400020)
                    );
                let count = state.hd_titles
                    && dim == 0x400020
                    && ((matches!(layer, 240 | 250 | 155)
                        && x >= 258.
                        && !state.equipment
                        && !state.config)
                        || (state.search && layer == 55 && y >= 100. && x >= 210.));
                if (state.hd_titles && layer == 155 && dim == 0x1000100 && x == 289.)
                    || choice
                    || inherited
                    || count
                    || heading
                    || list
                    || (name && state.search && dim == 0x4000100)
                    || (layer == 243
                        && ((dim == 0x4000100 && state.map && y == 1.)
                            || (dim == 0x800400 && y == 15.)))
                    || (layer == 155
                        && state.rewards.showing
                        && ((dim == 0x800400 && matches!(y, 178. | 190. | 194.))
                            || dim == 0x400020))
                    || (state.stats
                        && state.hd_titles
                        && matches!(layer, 234 | 246 | 247)
                        && dim == 0x400020
                        && bottom - y == 8.)
                    || (state.stats
                        && matches!(layer, 233 | 245 | 246)
                        && dim == 0x800400
                        && (14. ..188.).contains(&y))
                    || (state.hd_titles
                        && ((state.mission && layer == 155 && dim == 0x1000100 && y == 0.)
                            || (state.mission_rows && layer == 37 && x == 68. && y == 224.)
                            || (layer == 155
                                && dim == 0x2000100
                                && right - x == 42.
                                && bottom - y == 28.)))
                {
                    ink::record_at(true, r, v, inherited);
                }
            }
            hits::record(r, layer, v);
            if layer == 155 && dim == 0x1000080 && state.rewards.showing {
                state.rewards.lower([x, y, right, bottom]);
            }
            if layer == 255 && tile && state.panorama_texture == dim {
                state.panorama = true;
                // The roll stops with the last tile flush against the
                // bottom edge. Its copyright line stays below the logo.
                state.credit_footer = dim == 0x2000200 && x == -96. && bottom == 240.;
            }
            if dim == 0x1000100 && layer == 254 && [x, y, right, bottom] == [-8., -8., 328., 248.] {
                state.map = true
            }
            if state.map && dim == 0x1000100 && layer == 236 && x == 57. && y == 24. {
                state.legend = true
            }
            BATCH.set(state);
            return;
        }
        TOP => {
            state.seen = true;
            if layer == 53 && tile {
                state.panorama_texture = dim;
            }
        }
        _ => return,
    }
    // The battle flash covers the entire upper LCD. Its lower fade
    // lags behind, passing through the colours of a menu and a choice.
    if layer == 0
        && dim == 0x800080
        && [x, y, right, bottom] == [0., 0., 400., 240.]
        && v[0][1] == [1.; 4]
        && v.iter().all(|p| p[2][..2] == [0.; 2])
    {
        state.whiteout = true;
    }
    if layer == 155 && state.style == Style::Immersive {
        state.rewards.upper(dim, [x, y, right, bottom], v);
    }
    if layer == 43 && dim == 0x800040 && x >= 300. && y == 9. && right - x == 12. && bottom == 35. {
        state.search = true
    }
    if matches!(layer, 155 | 241) && dim == 0x1000100 {
        state.scanning = true
    }
    if state.search
        && layer == 43
        && dim == 0x800040
        && y == 198.
        && bottom == 240.
        && right - x == 64.
    {
        state.party = true
    }
    if state.style == Style::Immersive && state.party && layer == 43 && y >= 198. {
        field_card(&mut state, dim, [x, y, right, bottom], v);
    }
    // The split HP gauge persists behind equipment and fusion prompts.
    if state.ink
        && layer == 52
        && dim == 0x1000100
        && [x, y, right, bottom] == [-8., 11., 99., 33.]
        && r[REG_TEXTURE0_FORMAT] == 0
    {
        state.source_sheet = true;
    }
    if layer == 52 && dim == 0x1000100 && [x, y, right, bottom] == [-16., 49., 117., 63.] {
        state.stats = true;
    }
    // Identify the live sheet by its own frame. A menu in the process
    // of closing may still contain the previous page's descriptions.
    if layer == 42 && dim == 0x2000100 && [x, y, right, bottom] == [16., 84., 384., 218.] {
        state.mission = true;
    }
    if layer == 42 {
        // The heading is submitted before the journal body. Identify
        // the Client strip locally, without using the last frame's page.
        if state.ink
            && dim == 0x2000100
            && [x, y, right, bottom] == [14., 33., 54., 47.]
            && v[0][2][0] == 372. / 512.
        {
            state.journal_heading = true;
        }
        // The lesson slides in horizontally above the still-live item list.
        if dim == 0x2000100 && y == 30. && bottom == 218. && right - x == 368. {
            state.tutorial = true;
        }
        if dim == 0x2000100 && [x, y, right, bottom] == [-2., 224., 402., 242.] {
            state.scroll_hint = true;
        }
        if (dim == 0x800080 && [x, y, right, bottom] == [0., 0., 400., 240.])
            || (dim == 0x2000100 && y == 3. && bottom == 17. && right - x == 132.)
        {
            state.lab_header_or_shade = true;
        }
    }
    if layer == 52 && dim == 0x1000040 && [x, y, right, bottom] == [217., 101., 391., 139.] {
        state.level_up = true;
    }
    if layer == 52 && dim == 0x1000100 && [x, y, right, bottom] == [221., 87., 241., 101.] {
        state.skill_panel = true;
    }
    if layer == 52 && dim == 0x1000100 && [x, y, right, bottom] == [221., 123., 241., 137.] {
        state.equipment = true;
    }
    if layer == 37 && dim == 0x2000100 {
        if y == 163. && bottom == 187. && (right - x).abs() == 100. {
            state.prompt = true
        }
        if right - x >= 400. && y >= 150. {
            state.dialogue = true;
            if state.ink && state.stats {
                ink::shade_status(y, v[0][1][3]);
            }
        }
    }
    if state.stats
        && (state.equipment || state.skill_panel)
        && layer == 52
        && dim == 0x4000100
        && r[REG_TEXTURE0_FORMAT] == 11
        && (101. ..=191.).contains(&y)
    {
        if let Some(pen) = &mut state.pen {
            pen.label(v, 244., 385.);
        }
    }
    // The lower-right moon on the fusion LCD includes a frame, a rotating
    // phase and a label. Move the run together before the portrait behind
    // it gets composited, on the parent, source and inheritance pages.
    if state.style == Style::Immersive
        && layer == 43
        && dim == 0x800080
        && r[REG_TEXTURE0_FORMAT] == 4
        && x >= 309.
        && y >= 204.
    {
        state.fusion_moon |= [x, y, right, bottom] == [309., 213., 321., 239.];
        if state.fusion_moon {
            place(v, 309., 204., 316., 2., 0.82);
        }
    }
    BATCH.set(state);
    if state.ink
        && state.hd_titles
        && ((layer == 52 && dim == 0x1000100 && y == -1. && bottom == 13.)
            || (layer == 37
                && state.prompt
                && state.style == Style::Immersive
                && dim == 0x2000100
                && y == 168.
                && bottom == 182.)
            || (state.stats && layer == 52 && right <= 210. && matches!(dim, 0x1000100 | 0x400020))
            || (state.journal_heading
                && layer == 42
                && dim == 0x2000100
                && x == 14.
                && matches!(y, 33. | 53.))
            || (layer == 155 && state.rewards.showing && dim == 0x400020))
    {
        ink::record(false, r, v);
    }
    // Move only the native right-hand plate. Its three-piece background,
    // text runs, icons and pulsing highlight must have one pivot. The
    // character behind it and stat deltas keep their original size.
    if state.style == Style::Immersive
        && layer == 52
        && state.stats
        && (214. ..400.).contains(&x)
        && y >= 86.
        && bottom <= 211.
        && bottom - y <= 23.
    {
        if state.equipment {
            place(v, 307., 123., 301., 85., 0.76);
        } else if state.skill_panel {
            place(v, 307., 87., 331., 81., 0.62);
        }
        if state.ink
            && (state.skill_panel || state.equipment)
            && ((x >= 244. && dim == 0x4000100 && bottom - y == 14.)
                || (state.hd_titles && x == 232. && right == 312. && matches!(y, 88. | 124.)))
        {
            ink::record(false, r, v);
        }
    }
    if state.viewport != Viewport::default() {
        state.viewport.hud(layer, dim, v);
    }
    if state.ink
        && state.hd_titles
        && matches!(
            (layer, dim),
            (43, 0x800080 | 0x800040)
                | (241, 0x800080)
                | (54 | 56, 0x1000080)
                | (55, 0x400020)
                | (155, 0x1000080 | 0x2000100)
        )
    {
        ink::record(false, r, v);
    }
    if state.ink
        && state.source_sheet
        && layer == 52
        && ((state.hd_titles && dim == 0x1000100 && x == 20. && y == 36.)
            || (dim == 0x4000100
                && x >= 32.
                && right <= 176.
                && (49. ..=139.).contains(&y)
                && (y - 49.) % 18. == 0.)
            || (dim == 0x1000040 && (11. ..=13.).contains(&y)))
    {
        ink::record(false, r, v);
    }
    if state.ink
        && r[REG_TEXTURE0_FORMAT] == 11
        && ((layer == 35 && matches!(dim, 0x1000200 | 0x800100) && y >= 160. && bottom <= 244.)
            || (matches!((layer, y), (54, 202.) | (55, 203.) | (52, -1.)) && dim == 0x4000100)
            || (matches!((layer, y), (37, 196.) | (41, 26.)) && dim == 0x1000040)
            || (layer == 37
                && state.prompt
                && state.style == Style::Immersive
                && dim == 0x1000040
                && y == 166.
                && bottom == 186.)
            || (layer == 42 && dim == 0x1000040 && state.mission && y >= 85. && bottom <= 218.)
            || (layer == 42
                && state.journal_heading
                && matches!((dim, y), (0x1000040, 11.) | (0x4000100, 33. | 53.)))
            || (layer == 52 && state.stats && dim == 0x1000040 && (11. ..=13.).contains(&y))
            || (layer == 43 && state.party && dim == 0x800400 && y == 199.)
            || (layer == 155
                && state.rewards.showing
                && (matches!((dim, y), (0x800400, 38.) | (0x4000100, 185.)))))
    {
        ink::record(false, r, v);
    }
    if state.style == Style::Immersive || !state.search || state.scanning {
        return;
    }
    let cx = (x + right) * 0.5;
    if layer == 43 && state.party && y >= 175. {
        let band = dim == 0x800040;
        match state.style {
            Style::Immersive => {}
            Style::Navigation => {
                // The four complete cards are placed by the compositor. The
                // horizontal strip title would be cut in half by the crop.
                if band && y < 198. {
                    place(v, 0., 0., 0., 260., 1.)
                }
            }
            Style::Visor => {
                if band {
                    if right - x > 60. && y >= 188. {
                        place(v, 0., 0., 0., 260., 1.)
                    } else {
                        place(v, 0., 179., 0., 53., 1.)
                    }
                } else {
                    let slot = (cx / 100.).floor().clamp(0., 3.);
                    place(v, slot * 100., 198., 0., 71. + slot * 42., 1.)
                }
            }
        }
    } else if layer == 43 && state.docked && y < 80. {
        let side = (400. - SOURCE_W) * 0.5;
        if x >= 300. {
            place(v, 400., 0., 400. - side, 0., 2. / 3.)
        } else if x < 100. {
            place(v, 0., 0., side, 0., 2. / 3.)
        } else {
            place(v, 200., 14., 195., 36., 2. / 3.)
        }
    } else if layer == 37
        && state.prompt
        && state.party
        && y >= 162.
        && bottom <= 188.
        && x >= 99.
        && right <= 301.
    {
        match state.style {
            Style::Immersive => {}
            Style::Navigation => place(v, 200., 175., 200., 177., 0.82),
            Style::Visor => place(v, 200., 175., 200., 218., 1.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_keeps_the_cursor_and_both_badge_passes_inside_one_row() {
        let draw = |layer, dim, x, y, r, b| {
            let mut v = [[[0.; 4]; 16]; 4];
            v[0][0] = [x, y, 0., 1.];
            v[3][0] = [r, b, 0., 1.];
            journal_row(layer, dim, &mut v);
            (v[0][0], v[3][0])
        };
        for i in 0..9 {
            let y = 18. * i as f32;
            let (a, b) = draw(154, 0x1000100, 0., y + 17., 20., y + 47.);
            assert_eq!((a[1], b[1]), (y + 22., y + 46.));
            let badge = draw(154, 0x1000100, -1., y + 21., 35., y + 35.);
            assert_eq!(badge, draw(155, 0x1000100, -1., y + 27., 35., y + 41.));
            let big = draw(154, 0x1000040, 30., y + 23., 42., y + 43.);
            let small = draw(155, 0x4000100, 34., y + 27., 42., y + 41.);
            assert_eq!(big.0[0], small.0[0]);
            assert!(badge.1[0] < big.0[0]);
        }
        let (a, _) = draw(45, 0x4000100, 34., 189., 41., 203.);
        assert_eq!(a, [34., 189., 0., 1.]);
    }

    #[test]
    fn fusion_moon_moves_with_its_frame_only() {
        let mut vs = ShaderUnit::new();
        vs.program[0] = 0x90000006;
        let mut regs = [0u32; 0x300];
        regs[REG_FRAMEBUFFER_DIMENSIONS] = TOP;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x800080;
        regs[REG_TEXTURE0_FORMAT] = 4;
        let draw = |[x, y, r, b]: [f32; 4]| {
            let mut v = [[[0.; 4]; 16]; 4];
            v[0][0] = [x, y, 43. / 256., 1.];
            v[3][0] = [r, b, 43. / 256., 1.];
            quad(1., &regs, &vs, &mut v);
            (v[0][0], v[3][0])
        };
        BATCH.set(Hud::default());
        let phase = [366., 204., 398., 236.];
        let frame = [309., 213., 321., 239.];
        assert_eq!(draw(phase).0[1], 204.);
        draw(frame);
        let (a, b) = draw(phase);
        assert!(a[1] >= 0. && b[1] < 32. && b[0] <= 400.);
        assert_eq!(draw([340., 212., 362., 219.]).0[1], a[1] + 8. * 0.82);
        BATCH.set(Hud {
            style: Style::Navigation,
            ..Hud::default()
        });
        draw(frame);
        assert_eq!(draw(phase).0[1], 204.);
        BATCH.take();
    }

    #[test]
    fn panorama_requires_matching_artwork_on_both_screens() {
        let mut vs = ShaderUnit::new();
        vs.program[0] = 0x90000006;
        let draw = |screen, layer: f32, dim: u32, x: f32, y: f32| {
            let mut regs = [0u32; 0x300];
            regs[REG_FRAMEBUFFER_DIMENSIONS] = screen;
            regs[REG_TEXTURE0_DIMENSIONS] = dim;
            let mut verts = [[[0.; 4]; 16]; 4];
            verts[0][0] = [x, y, layer / 256., 1.];
            verts[3][0] = [x + (dim >> 16) as f32, y + (dim & 0xffff) as f32, 0., 1.];
            quad(1., &regs, &vs, &mut verts);
        };
        BATCH.set(Hud::default());
        draw(TOP, 53., 0x2000200, -56., 40.);
        draw(BOTTOM, 255., 0x2000400, -76., -408.);
        assert!(!BATCH.get().panorama);
        draw(BOTTOM, 255., 0x2000200, -96., -271.);
        assert!(BATCH.get().panorama && !BATCH.get().credit_footer);
        draw(BOTTOM, 255., 0x2000200, -96., -272.);
        assert!(BATCH.take().credit_footer);
        draw(TOP, 53., 0x4000200, -444., -201.);
        draw(BOTTOM, 255., 0x4000200, -531., -221.);
        let scene = BATCH.take();
        assert!(scene.panorama && !scene.credit_footer);
    }

    #[test]
    fn lesson_excludes_the_mission_sheet_and_waits_for_both_lcds() {
        let mut regs = [0u32; 0x300];
        regs[REG_FRAMEBUFFER_DIMENSIONS] = TOP;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x2000100;
        let mut vs = ShaderUnit::new();
        vs.program[0] = 0x90000006;
        let draw = |x, y| {
            BATCH.set(Hud::default());
            let mut verts = [[[0.; 4]; 16]; 4];
            verts[0][0] = [x, y, 42. / 256., 1.];
            verts[3][0] = [x + 368., 218., 42. / 256., 1.];
            quad(1., &regs, &vs, &mut verts);
            BATCH.take()
        };
        let mission = draw(16., 84.);
        assert!(mission.mission && !mission.tutorial);
        assert!(draw(263., 30.).tutorial);
        let mut field = Field::default();
        let lab = Hud {
            seen: true,
            lab_header_or_shade: true,
            ..Hud::default()
        };
        field.submit(1, draw(16., 30.));
        field.submit(2, lab);
        assert!(field.visible.tutorial);
        for i in 3..10 {
            field.submit(i, lab);
            field.submit(i, Hud::default());
            assert!(field.visible.tutorial_exit && !field.visible.tutorial);
        }
        field.submit(10, lab);
        assert!(!field.visible.tutorial_exit);
        field.submit(11, draw(16., 30.));
        field.submit(12, mission);
        field.submit(13, lab);
        assert!(field.visible.mission && !field.visible.tutorial_exit);
    }

    #[test]
    fn keep_presented_hud_until_the_guest_swaps() {
        let mut field = Field::default();
        let first = Hud {
            seen: true,
            style: Style::Navigation,
            party: true,
            ..Hud::default()
        };
        let second = Hud {
            seen: true,
            style: Style::Visor,
            scanning: true,
            ..Hud::default()
        };
        field.submit(1, first);
        field.submit(2, second);
        for _ in 0..4 {
            field.submit(2, Hud::default());
            assert_eq!(field.visible.style, Style::Navigation);
            assert!(field.visible.party);
            assert!(!field.visible.scanning);
        }
        field.submit(3, Hud::default());
        assert!(field.visible.scanning);
        assert_eq!(field.visible.style, Style::Visor);
        assert_eq!(Style::default(), Style::Immersive);
    }

    #[test]
    fn names_clear_the_face_in_all_four_field_cards() {
        let mut state = Hud {
            prior_labels: [69; 4],
            ..Hud::default()
        };
        for left in [0., 100., 200., 300.] {
            let mut v = [Vertex::default(); 4];
            v[0][1][3] = 0.9;
            field_card(
                &mut state,
                0x800080,
                [left + 61., 201., left + 97., 211.],
                &mut v,
            );
            assert_eq!(v[0][1][3], 0.);
            v[3][0] = [left + 73., 210., 0., 1.];
            field_card(
                &mut state,
                0x800400,
                [left + 68., 199., left + 73., 210.],
                &mut v,
            );
            assert_eq!(&v[3][0][..2], &[left + 59., 210.]);
            v[0][0][1] = 203.;
            v[3][0][1] = 235.;
            v[0][1][3] = 1.;
            field_card(
                &mut state,
                0x200020,
                [left + 63., 203., left + 95., 235.],
                &mut v,
            );
            assert_eq!([v[0][0][1], v[3][0][1], v[0][1][3]], [203., 235., 1.]);
        }
        assert_eq!(state.labels, [69; 4]);
    }

    #[test]
    fn scanner_keeps_original_cards_and_sliding_search_is_recognized() {
        let mut regs = [0u32; 0x300];
        regs[REG_FRAMEBUFFER_DIMENSIONS] = TOP;
        let mut vs = ShaderUnit::new();
        vs.program[0] = 0x90000006;
        for scan in [false, true] {
            BATCH.set(Hud {
                style: Style::Visor,
                ..Default::default()
            });
            let mut draw = |dim, layer: f32, x, y, w: f32, h: f32| {
                regs[REG_TEXTURE0_DIMENSIONS] = dim;
                let mut verts = [[[0.; 4]; 16]; 4];
                verts[0][0] = [x, y, layer / 256., 1.];
                verts[3][0] = [x + w, y + h, layer / 256., 1.];
                quad(1., &regs, &vs, &mut verts);
                verts[0][0]
            };
            if scan {
                draw(0x1000100, 155., 116., 180., 64., 20.);
            }
            draw(0x800040, 43., 316., 9., 12., 26.);
            draw(0x800040, 43., 0., 198., 64., 42.);
            let [x, y, ..] = draw(0x800080, 43., 102., 198., 60., 15.);
            assert!(BATCH.get().party);
            assert_eq!(BATCH.get().scanning, scan);
            assert_eq!((x, y), if scan { (102., 198.) } else { (2., 113.) });
        }
        BATCH.set(Hud::default());
    }
}
