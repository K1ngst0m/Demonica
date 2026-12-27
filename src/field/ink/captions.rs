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
    // These plates contain complete artwork. Use the guest quad and its
    // exact UVs, including the original tracking, bearings and keyline.
    let tile = |text| {
        Some(Label {
            text,
            plate: Tile(page, cell.map(|v| v as u8)),
            width: 1.,
            height: 1.,
            shift: 0.,
        })
    };
    let (text, plate, width, height) = match (page, cell) {
        (Gauge, [39, 19, 34, 7]) => return tile("SEARCH"),
        (Moon, [82, 1, 21, 7]) => return tile("FULL"),
        (Moon, [82, 9, 21, 7]) => return tile("HALF"),
        (Moon, [104, 1, 17, 7]) => return tile("NEW"),
        (Moon, [104, 9, 22, 7]) => return tile("MOON"),
        (Moon, [117, 17, 6, 7]) => return tile("/"),
        (Moon, [u @ 82..=110, v @ (17 | 25), 6, 7]) if (u - 82) % 7 == 0 => {
            let n = (u - 82) / 7 + (v - 17) / 8 * 5;
            return tile(["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"][n]);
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
        (Target, [0, v @ (92 | 106), 52, 14]) => {
            return tile(if v == 92 { "Not Reg" } else { "In Stock" })
        }
        (Target, [u @ 27..=117, 0, 15, 15]) if (u - 27) % 15 == 0 => {
            return Some(super::status::affinity((u - 27) / 15));
        }
        (Target, [77, 64, 33, 7]) => return tile("TARGET"),
        (Target, [105, 56, 12, 7]) => return tile("HP"),
        (Target, [39, 56, 64, 7]) => return tile("ANALYZE LEVEL"),
        (Target | Results, [39, 80, 21, 7]) => return tile("LEVEL"),
        (Results, [172, 10, 84, 18]) => return tile("RESULT"),
        (Results, [39, 72, 53, 7]) => return tile("ITEMS FOUND"),
        (Results, [69, 64, 23, 7]) => return tile("NEXT"),
        (Results, [39, 88, 48, 7]) => return tile("ANALYZE Lv"),
        (Results, [39, 88, 63, 7]) => return tile("ANALYZE Lv UP!"),
        (Results, [39, 64, 28, 7]) => return tile("ENEMY"),
        (Results, [100, 72, 18, 7]) => return tile("MAX"),
        (Results, [62, 80, 40, 7]) => return tile("LEVEL UP!"),
        (Results, [1, 38, 8, 7]) => return tile("Lv"),
        (Results, [1, 27, 14, 10]) => return tile("Lv"),
        // The pulsing green halo has its own adjacent UV and animation.
        (Results, [177, 46, 78, 18]) => return tile("LEVEL UP"),
        (Results, [u @ (84 | 95 | 106 | 117), 114, 11, 14]) => {
            return tile(["0", "1", "2", "3"][(u - 84) / 11])
        }
        (Config, [0, 54, 64, 10]) => ("CONFIG", Title, 44., 7.9),
        (Config, [0, 34, 54, 10]) => ("SETTING", Title, 42., 7.6),
        (Config, [0, 44, 54, 10]) => ("FUNCTION", Title, 46., 7.6),
        (Config, [69, 35, 18, 10]) => return tile("MIN"),
        (Config, [69, 45, 18, 10]) => return tile("MAX"),
        (Config, [15, 0, 10, 14]) => ("L", Arrow(false), 4.6, 5.6),
        (Config, [25, 0, 10, 14]) => ("R", Arrow(true), 5., 5.6),
        (Journal, [112, 236, 14, 10]) | (TargetList | Fusion, [94, 118, 14, 10]) => {
            return tile("MP")
        }
        (SourceSkill, [156, 60, 100, 10]) => ("DEMON SOURCE SKILL", Title, 94., 7.2),
        (SourceSkill, [0, 15, 36, 10]) => ("COST", Title, 23., 7.3),
        (super::Page::Tab, [72, 84, 36, 12]) => ("LIST", super::status::Plate::Tab, 25., 8.4),
        (Journal | SourceSkill, [0, 5, 36, 10]) => ("NAME", Title, 24., 7.3),
        (Journal, [0, 25, 36, 10]) => ("STOCK", Title, 30., 7.3),
        (Journal, [0, 246, 54, 10]) => return tile("STOCK"),
        (super::Page::Tab, [72, 0, 36, 12]) => ("SKILL", super::status::Plate::Tab, 30., 8.4),
        (super::Page::Tab, [144, 0, 36, 12]) if lower => {
            ("RESET", super::status::Plate::Tab, 33., 8.4)
        }
        (super::Page::Tab, [27, 243, 12, 12]) if lower => ("X", Button('X'), 1., 1.),
        (Fusion, [74, 98, 14, 14]) if lower => ("Y", Button('Y'), 1., 1.),
        (Briefing, [453, 223, 14, 14]) if !lower => ("A", Button('A'), 1., 1.),
        (Fusion, [156, 30, 100, 10]) if lower => ("INHERITING", Title, 64., 7.4),
        (Fusion, [156, 40, 100, 10]) if lower => ("PARENT SKILL", Title, 81., 7.4),
        (Fusion, [0, 41, 36, 14]) if lower => return tile("UNREG"),
        (Status, [0, 130, 60, 14]) if !lower => return tile("UNREG"),
        (Visor, [44, 92, 84, 12]) if !lower => return tile("DISCOVERY"),
        (Visor, [44, 104, 84, 12]) if !lower => return tile("SCANNING"),
        (Visor, [44, 116, 84, 12]) if !lower => return tile("COMPLETE"),
        (Fusion, [70, 80, 40, 7]) => return tile("FUSION Lv"),
        _ => return None,
    };
    Some(Label {
        text,
        plate,
        width: width / cell[2] as f32,
        height: height / cell[3] as f32,
        shift: 0.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visor_tint_and_registration_masks_follow_their_own_lcd() {
        for (page, cell, lower, text) in [
            (Page::Visor, [44, 92, 84, 12], false, "DISCOVERY"),
            (Page::Visor, [44, 104, 84, 12], false, "SCANNING"),
            (Page::Visor, [44, 116, 84, 12], false, "COMPLETE"),
            (Page::Status, [0, 130, 60, 14], false, "UNREG"),
            (Page::Fusion, [0, 41, 36, 14], true, "UNREG"),
        ] {
            let mut color = [110, 240, 255, 164];
            let l = read(page, cell, lower, &mut color).unwrap();
            assert_eq!(l.text, text);
            assert_eq!(
                l.plate,
                super::super::status::Plate::Tile(page, cell.map(|v| v as u8))
            );
            assert_eq!(color, [110, 240, 255, 164]);
            assert!(read(page, cell, !lower, &mut color).is_none());
        }
        assert!(read(Page::Visor, [44, 80, 84, 12], false, &mut [255; 4]).is_none());
        assert_eq!(
            read(Page::Tab, [144, 0, 36, 12], true, &mut [255; 4])
                .unwrap()
                .text,
            "RESET"
        );
    }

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
