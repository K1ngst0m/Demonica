//! Replay paired LCD dumps through the shipping layout, without rerunning
//! guest simulation. Manifest columns: key group scene reference top bottom.
use crate::{field::Hud, view::Layout};
use std::{fs, io::BufReader, path::Path};
use zakuro_core::Screen;
fn load(path: &Path) -> Screen {
    let mut reader = png::Decoder::new(BufReader::new(fs::File::open(path).unwrap()))
        .read_info()
        .unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    (bytes.into(), info.width, info.height)
}

#[test]
#[ignore = "Requires local paired LCD dumps"]
fn render_catalog() {
    let base = std::env::var_os("DEMONICA_REVIEW").unwrap();
    let dir = Path::new(&base);
    let only = std::env::var("REVIEW_ONLY").unwrap_or_default();
    fs::create_dir_all(dir.join("review")).unwrap();
    for entry in fs::read_to_string(dir.join("pairs")).unwrap().lines() {
        let fields: Vec<_> = entry.split_whitespace().collect();
        let key = fields[0];
        if !only.is_empty() && !only.split(',').any(|v| fields[..3].contains(&v)) {
            continue;
        }
        let lcd = |folder: &str, col: usize| {
            let full = dir.join(folder).join(format!("{key}.png"));
            load(
                if full.exists() && std::env::var_os("REVIEW_NATIVE").is_none() {
                    full
                } else {
                    dir.join(fields[col])
                }
                .as_path(),
            )
        };
        let lower = lcd("lower", 5);
        let mut hud = Hud::default();
        let notes = fs::read_to_string(dir.join("hud").join(key)).unwrap_or_default();
        hud.stats = notes.contains("stats: true");
        hud.mission = notes.contains("mission: true");
        hud.tutorial = notes.contains("tutorial: true");
        hud.scroll_hint = notes.contains("scroll_hint: true");
        hud.tutorial_exit = notes.contains("tutorial_exit: true");
        hud.level_up = notes.contains("level_up: true");
        hud.skill_panel = notes.contains("skill_panel: true");
        hud.equipment = notes.contains("equipment: true");
        hud.search = notes.contains("search: true");
        hud.party = notes.is_empty() || notes.contains("party: true");
        hud.dialogue = notes.contains("dialogue: true");
        hud.legend = notes.contains("legend: true");
        hud.scanning = notes.contains("scanning: true");
        let mut plan = Layout::new(&lower, false, false, hud, false);
        crate::view::PageFlow::default().advance(&mut plan, &lower, 1, hud);
        if matches!(plan.page, "field-choice" | "choice" | "difficulty") {
            assert!(plan.choices.is_some(), "no cursor in {key}");
        }
        for part in &plan.parts {
            let (sw, sh) = if let Some(i) = part.rim {
                let (_, w, h) = &plan.rims[i];
                assert!(!part.active);
                (*w as f32, *h as f32)
            } else {
                (if part.lower { 320. } else { 400. }, 240.)
            };
            for ([x, y, w, h], width, height) in [(part.dest, 400., 240.), (part.source, sw, sh)] {
                assert!(
                    x >= -0.01
                        && y >= -0.01
                        && x + w <= width + 0.01
                        && y + h <= height + 0.01
                        && w > 0.
                        && h > 0.,
                    "{key} {part:?}"
                );
            }
        }
        println!(
            "ROW {key} {} {} {} {}",
            plan.page, fields[1], fields[2], lower.2
        );
        if std::env::var_os("REVIEW_CHECK").is_some() {
            continue;
        }
        let image = plan.snapshot(&lcd("upper", 4), &lower, (1200, 720));
        crate::save(&dir.join("review").join(format!("{key}.png")), &image).unwrap();
    }
}
