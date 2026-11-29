pub(crate) const DOF_VARIABLE: &str = "NMSPhotoFocus";
pub(crate) const FLARE_VARIABLE: &str = "NMSPhotoLensFlare";
pub(crate) const FOCUS_DISTANCES: [f32; 13] = [
    0.5, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 72.0, 100.0,
];
pub(crate) const FOCUS_WIDTHS: [f32; 6] = [0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

#[derive(Clone, Copy, Default)]
pub(crate) struct Focus {
    pub mode: usize,
    pub distance: usize,
    pub width: usize,
}

impl Focus {
    pub const MODES: [usize; 3] = [1, 2, 3];

    pub fn selector(self) -> i32 {
        if !Self::MODES.contains(&self.mode)
            || self.distance >= FOCUS_DISTANCES.len()
            || self.width >= FOCUS_WIDTHS.len()
        {
            return 0;
        }
        (1 + ((self.mode - 1) * FOCUS_DISTANCES.len() + self.distance) * FOCUS_WIDTHS.len()
            + self.width) as i32
    }

    pub fn uniform(self) -> [f32; 4] {
        let distance = FOCUS_DISTANCES[self.distance];
        let width = FOCUS_WIDTHS[self.width] * if self.mode == 3 { 0.25 } else { 1.0 };
        let near = (distance - width / 2.0).max(0.05);
        let strength = if self.mode == 1 { 0.45 } else { 1.0 };
        [strength, distance + width / 2.0, near, width.max(0.1)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn focus_presets_bind_to_distinct_native_shader_parameters() {
        let mut selectors = BTreeSet::new();
        for mode in Focus::MODES {
            for distance in 0..FOCUS_DISTANCES.len() {
                for width in 0..FOCUS_WIDTHS.len() {
                    let focus = Focus {
                        mode,
                        distance,
                        width,
                    };
                    assert!(selectors.insert(focus.selector()));
                    let [strength, far, near, transition] = focus.uniform();
                    assert!(strength > 0.0 && near > 0.0 && far > near && transition > 0.0);
                }
            }
        }
        assert!(!selectors.contains(&Focus::default().selector()));
        let near = Focus {
            mode: 3,
            distance: 3,
            width: 4,
        };
        let normal = Focus { mode: 2, ..near };
        assert!(near.uniform()[3] < normal.uniform()[3]);
        assert!(near.uniform()[1] - near.uniform()[2] < normal.uniform()[1] - normal.uniform()[2]);
    }
}
