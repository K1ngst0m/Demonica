//! One record per complete caption. The two 256x128 masks share several
//! UVs with unrelated art. Only decode a cell after identifying the sheet.
use super::{
    status::{Label, Plate::*},
    Page,
};

pub(super) fn read(
    page: Page,
    cell: [usize; 4],
    lower: bool,
    color: &mut [u8; 4],
) -> Option<Label> {
    use Page::*;
    let rgb = |color: &mut [u8; 4], rgb: [u8; 3]| {
        for (c, v) in color.iter_mut().zip(rgb) {
            *c = ((*c as u16 * v as u16 + 127) / 255) as u8;
        }
    };
    let (text, plate, width, height) = match (page, cell) {
        (Gauge, [39, 19, 34, 7]) => ("SEARCH", Console, 32., 5.3),
        (Moon, [82, 1, 21, 7]) => ("FULL", Console, 19.6, 5.2),
        (Moon, [82, 9, 21, 7]) => ("HALF", Console, 19.6, 5.2),
        (Moon, [104, 1, 17, 7]) => ("NEW", Console, 15.6, 5.2),
        (Moon, [104, 9, 22, 7]) => ("MOON", Console, 20.6, 5.2),
        (Moon, [117, 17, 6, 7]) => ("/", Console, 4.6, 5.2),
        (Moon, [u @ 82..=110, v @ (17 | 25), 6, 7]) if (u - 82) % 7 == 0 => {
            let n = (u - 82) / 7 + (v - 17) / 8 * 5;
            (
                ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"][n],
                Console,
                4.6,
                5.2,
            )
        }
        (Briefing, [475, 31, 36, 16]) if lower => {
            rgb(color, [65, 255, 255]);
            ("SELECT", Neon, 32., 8.)
        }
        (Briefing, [465, 1, 46, 14]) if !lower => {
            rgb(color, [53, 255, 255]);
            ("MONEY", Neon, 41., 8.4)
        }
        (Briefing, [477, 17, 34, 12]) if !lower => ("TOTAL", Neon, 30., 7.2),
        (Target, [0, v @ (92 | 106), 52, 14]) => (
            if v == 92 { "Not Reg" } else { "In Stock" },
            Registration,
            33.,
            7.3,
        ),
        (Target, [u @ 27..=117, 0, 15, 15]) if (u - 27) % 15 == 0 => {
            let name = ["Nu", "Rf", "Dr", "St", "Wk", "−", "?"][(u - 27) / 15];
            (name, Plain, if name == "Wk" { 13.5 } else { 11.6 }, 9.6)
        }
        (Target, [77, 64, 33, 7]) => ("TARGET", Console, 31., 5.2),
        (Target, [105, 56, 12, 7]) => ("HP", Console, 10.6, 5.2),
        (Target, [39, 56, 64, 7]) => ("ANALYZE LEVEL", Console, 62., 5.2),
        (Target | Results, [39, 80, 21, 7]) => ("LEVEL", Console, 19.7, 5.2),
        (Results, [172, 10, 84, 18]) => ("RESULT", Title, 79., 14.4),
        (Results, [39, 72, 53, 7]) => ("ITEMS FOUND", Console, 51., 5.2),
        (Results, [69, 64, 23, 7]) => ("NEXT", Console, 21.3, 5.2),
        (Results, [39, 88, 48, 7]) => ("ANALYZE Lv", Console, 46., 5.2),
        (Results, [39, 88, 63, 7]) => ("ANALYZE Lv UP!", Console, 61., 5.2),
        (Results, [39, 64, 28, 7]) => ("ENEMY", Console, 26., 5.2),
        (Results, [100, 72, 18, 7]) => ("MAX", Console, 16.5, 5.2),
        (Results, [62, 80, 40, 7]) => ("LEVEL UP!", Console, 38., 5.2),
        (Results, [1, 38, 8, 7]) => ("Lv", Console, 7., 5.2),
        (Results, [1, 27, 14, 10]) => ("Lv", Console, 11., 7.2),
        // The pulsing green halo has its own adjacent UV and animation.
        (Results, [177, 46, 78, 18]) => ("LEVEL UP", Flash, 70., 9.2),
        (Results, [u @ (84 | 95 | 106 | 117), 114, 11, 14]) => {
            (["0", "1", "2", "3"][(u - 84) / 11], Outlined, 8.8, 9.4)
        }
        (Config, [0, 54, 64, 10]) => ("CONFIG", Title, 44., 7.9),
        (Config, [0, 34, 54, 10]) => ("SETTING", Title, 42., 7.6),
        (Config, [0, 44, 54, 10]) => ("FUNCTION", Title, 46., 7.6),
        (Config, [69, 35, 18, 10]) => ("MIN", Console, 14., 6.),
        (Config, [69, 45, 18, 10]) => ("MAX", Console, 14., 6.),
        (Config, [15, 0, 10, 14]) => ("L", Arrow(false), 4.6, 5.6),
        (Config, [25, 0, 10, 14]) => ("R", Arrow(true), 5., 5.6),
        (Journal, [112, 236, 14, 10]) | (TargetList, [94, 118, 14, 10]) => {
            ("MP", Console, 11., 5.4)
        }
        (SourceSkill, [156, 60, 100, 10]) => ("DEMON SOURCE SKILL", Title, 94., 7.2),
        (SourceSkill, [0, 15, 36, 10]) => ("COST", Title, 23., 7.3),
        (super::Page::Tab, [72, 84, 36, 12]) => ("LIST", super::status::Plate::Tab, 25., 8.4),
        (Journal | SourceSkill, [0, 5, 36, 10]) => ("NAME", Title, 24., 7.3),
        (Journal, [0, 25, 36, 10]) => ("STOCK", Title, 30., 7.3),
        (Journal, [0, 246, 54, 10]) => ("STOCK", Console, 26., 5.6),
        (super::Page::Tab, [72, 0, 36, 12]) => ("SKILL", super::status::Plate::Tab, 30., 8.4),
        (Fusion, [70, 80, 40, 7]) => ("FUSION Lv", Console, 38., 5.2),
        _ => return None,
    };
    Some(Label {
        text,
        plate,
        width: width / cell[2] as f32,
        height: height / cell[3] as f32,
        shift: if cell == [0, 246, 54, 10] { -0.18 } else { 0. },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identical_cells_are_not_shared_across_unrelated_sheets() {
        let text = |p, cell| read(p, cell, true, &mut [255; 4]).map(|l| l.text);
        assert_eq!(text(Page::Results, [39, 64, 28, 7]), Some("ENEMY"));
        assert_eq!(text(Page::Target, [39, 64, 28, 7]), None);
        assert_eq!(text(Page::Target, [177, 46, 78, 18]), None);
        assert_eq!(text(Page::Results, [177, 46, 78, 18]), Some("LEVEL UP"));
        assert_eq!(text(Page::Results, [177, 65, 78, 18]), None);
        for (i, name) in ["Nu", "Rf", "Dr", "St", "Wk", "−", "?"]
            .into_iter()
            .enumerate()
        {
            assert_eq!(text(Page::Target, [27 + 15 * i, 0, 15, 15]), Some(name));
        }
    }
}
