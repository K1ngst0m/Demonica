//! Demon Source and inheritance share a two-line description. Keep it at
//! native size alongside the moon, independent of the current row count.
use super::{Grid, Layout};

impl Layout {
    fn fusion_help(&mut self) {
        self.fill([320., 210., 80., 30.]);
        self.note(0., 210., 1.);
        self.add(false, [309., 202., 91., 38.], 324., 210., 30. / 38.);
    }

    pub(super) fn sources(&mut self, g: &Grid<'_>, keys: [bool; 6], skills: bool) {
        self.key_strip = Some(keys);
        // Source names and costs come from different columns. Only remove
        // the common blank portion, never an icon or part of a long name.
        let end = if skills { 137 } else { 188 };
        let name = (180..244)
            .rev()
            .find(|&x| {
                (26..end).any(|y| {
                    let a = g.rgb(x, y);
                    let b = g.rgb(244, y);
                    (0..3).any(|i| a[i].abs_diff(b[i]) > 65)
                })
            })
            .map_or(180., |x| (x + 3).min(244) as f32);

        // No Demon Source has no quantity or skill sheet. Keep the same
        // vertical pitch, but use the whole name column in that case.
        let empty = !skills
            && self.row_list.is_some_and(|l| l.focus == 0)
            && !(25..38).any(|y| (256..294).any(|x| g.rgb(x, y)[1] > 80));
        let k = 232. / (name + 76.);
        let name = if empty { 244. } else { name };
        let width = (name + 76.) * k;
        let left = if empty { (400. - width) / 2. } else { 0. };
        let height = (end - 12) as f32;
        let y = if skills { 50. } else { 210. - height * k };
        // Leave the source name and portrait in place. Move all six skill
        // slots below the portrait and keep the alternate tab in the header.
        if !skills && !empty {
            self.add(false, [10., 35., 169., 121.], width, 90., 168. / 169.);
        }
        self.fill([left, 32., width, y - 32.]);
        let label = (32. + y - 12.) / 2.;
        if skills {
            self.badge([51., 0., 183., 12.], 0., label, 1.);
        } else {
            self.badge([0., 0., 93., 12.], left, label, 1.);
            self.badge([236., 0., 84., 12.], left + width - 84., label, 1.);
        }
        if keys[1] {
            self.add(
                true,
                [69., 224., 35., 12.],
                if skills {
                    197.
                } else {
                    left + width / 2. - 17.
                },
                label,
                1.,
            );
        }
        self.add(true, [0., 12., name, height], left, y, k);
        self.add(true, [244., 12., 76., height], left + name * k, y, k);
        self.fusion_help();
    }

    pub(super) fn inheritance(&mut self, keys: [bool; 6]) {
        self.parts.clear();
        self.key_strip = Some(keys);
        self.console_back();
        // Keep the complete result sheet at left. The two active columns
        // below the portrait replace the repeated upper skill names.
        let split = 180.;
        let stats = split / 208.;
        let rows = (400. - split) / 320.;
        let y = 210. - 176. * rows;
        self.add(false, [0., 0., 208., 224.], 0., 0., stats);
        self.badge([0., 0., 93., 12.], 0., 196., 1.);
        self.badge([236., 0., 84., 12.], split - 84., 196., 1.);
        self.add(
            false,
            [210., 0., 190., y * 190. / 220.],
            split,
            0.,
            220. / 190.,
        );
        self.add(true, [0., 12., 320., 176.], split, y, rows);
        // Confirm has its own row. Keep Reset by the source card.
        self.add(true, [175., 224., 35., 12.], 355., y + 9., 1.);
        self.fusion_help();
    }
}
