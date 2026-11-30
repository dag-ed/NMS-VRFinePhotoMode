use std::time::{Duration, Instant};

use half::f16;

use crate::settings::Size;

const SHOT_TIMEOUT: Duration = Duration::from_secs(8);

/// Matches a game's queued render command to one shutter invocation.
pub struct DispatchTicket {
    expires_at: Instant,
    submitted: Option<u64>,
    early: Vec<u64>,
    claimed: bool,
}

impl DispatchTicket {
    pub fn new(now: Instant) -> Self {
        Self {
            expires_at: now + SHOT_TIMEOUT,
            submitted: None,
            early: Vec::new(),
            claimed: false,
        }
    }

    pub fn expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }

    pub(crate) fn can_match(&self, now: Instant) -> bool {
        !self.claimed && !self.expired(now)
    }

    pub fn submit(&mut self, now: Instant, ticket: u64) {
        if !self.can_match(now) || ticket & 0x8000_0000 != 0 {
            return;
        }
        if self.submitted.is_some() || self.early.contains(&ticket) {
            self.claimed = true;
            return;
        }
        self.submitted = Some(ticket);
    }

    pub fn claim(&mut self, now: Instant, ticket: u64, restore_pending: bool) -> bool {
        if !self.can_match(now) {
            return false;
        }
        match self.submitted {
            None => {
                if self.early.len() >= 64 {
                    self.claimed = true;
                } else if !self.early.contains(&ticket) {
                    self.early.push(ticket);
                }
                false
            }
            Some(submitted) if submitted == ticket && !restore_pending => {
                self.claimed = true;
                true
            }
            Some(_) => false,
        }
    }
}

/// The game reuses its photo texture, so only one accepted shutter can own it.
pub struct PendingReadback<T> {
    pub scene: usize,
    pub texture: usize,
    pub effects: T,
    expires_at: Instant,
}

impl<T> PendingReadback<T> {
    pub fn reserve(
        slot: &mut Option<Self>,
        now: Instant,
        scene: usize,
        texture: usize,
        effects: T,
    ) -> bool {
        if slot
            .as_ref()
            .is_some_and(|shot| shot.scene == scene && now < shot.expires_at)
        {
            return false;
        }
        *slot = Some(Self {
            scene,
            texture,
            effects,
            expires_at: now + SHOT_TIMEOUT,
        });
        true
    }

    pub fn take(slot: &mut Option<Self>, now: Instant, texture: usize) -> Option<T> {
        if slot.as_ref()?.texture != texture {
            return None;
        }
        let shot = slot.take()?;
        (now < shot.expires_at).then_some(shot.effects)
    }
}

fn squared_axis(position: usize, length: usize) -> f32 {
    let distance = (2 * position).abs_diff(length - 1) as f32 / length as f32;
    0.5 * distance * distance
}

pub(crate) struct Vignette {
    x_squared: Vec<f32>,
    height: usize,
    strength: f32,
}

impl Vignette {
    pub(crate) fn new(size: Size, percent: u8) -> Self {
        let width = size.width() as usize;
        Self {
            x_squared: (0..width).map(|x| squared_axis(x, width)).collect(),
            height: size.height() as usize,
            strength: f32::from(percent.min(100)) / 100.0,
        }
    }

    pub(crate) fn apply_rows(&self, first: usize, pixels: &mut [u8]) {
        if self.strength == 0.0 {
            return;
        }
        let stride = self.x_squared.len() * 8;
        for (y, row) in pixels.chunks_exact_mut(stride).enumerate() {
            let y_squared = squared_axis(first + y, self.height);
            for (&x_squared, pixel) in self.x_squared.iter().zip(row.as_chunks_mut::<8>().0) {
                // Leave the centre flat and fade symmetrically toward the corners.
                let t = (x_squared + y_squared - 0.25) * (4.0 / 3.0);
                if t <= 0.0 {
                    continue;
                }
                let retain = 1.0 - self.strength * t * t * (3.0 - 2.0 * t);
                for channel in pixel[..6].as_chunks_mut::<2>().0 {
                    let value = f16::from_le_bytes(*channel).to_f32();
                    *channel = f16::from_f32(value * retain).to_le_bytes();
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) fn apply_vignette(pixels: &mut [u8], size: Size, percent: u8) {
    Vignette::new(size, percent).apply_rows(0, pixels);
}

pub fn portal_glyphs(compact: [u16; 6], planet_index: u16) -> String {
    let [x, z, y, _, system, _] = compact;
    let planet = planet_index.wrapping_add(1).min(15);
    let system = system.min(4095);
    format!(
        "{planet:X}{system:03X}{:02X}{:03X}{:03X}",
        y & 255,
        z & 4095,
        x & 4095
    )
}

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose(pub [[f32; 4]; 4]);

impl Pose {
    pub(crate) fn rolled(mut self, degrees: f32) -> Self {
        if degrees != 0.0 {
            let (sin, cos) = degrees.to_radians().sin_cos();
            for axis in 0..4 {
                let right = self.0[0][axis];
                let up = self.0[1][axis];
                self.0[0][axis] = cos * right + sin * up;
                self.0[1][axis] = -sin * right + cos * up;
            }
        }
        self
    }

    pub fn from_eye(self, origin: [f32; 3]) -> Option<Self> {
        if !self.0.iter().flatten().all(|lane| lane.is_finite())
            || !origin
                .iter()
                .all(|axis| axis.is_finite() && axis.abs() <= 0.2)
        {
            return None;
        }
        let mut result = self;
        for lane in 0..4 {
            let shift = origin
                .iter()
                .enumerate()
                .map(|(axis, amount)| f64::from(*amount) * f64::from(self.0[axis][lane]))
                .sum::<f64>();
            result.0[3][lane] = (f64::from(self.0[3][lane]) + shift) as f32;
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roll_rotates_only_the_image_plane() {
        let original = Pose([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [2.0, 3.0, 4.0, 1.0],
        ]);
        assert_eq!(original.rolled(0.0), original);
        let right = original.rolled(90.0);
        assert!((right.0[0][1] - 1.0).abs() < 1e-6);
        assert!((right.0[1][0] + 1.0).abs() < 1e-6);
        assert_eq!(right.0[2..], original.0[2..]);
    }

    #[test]
    fn tickets_match_at_most_once_after_the_previous_stage_resets() {
        let now = Instant::now();
        let big_ticket = (2 << 32) + 12;
        let mut ticket = DispatchTicket::new(now);
        ticket.submit(now, big_ticket);
        assert!(!ticket.claim(now, 12, false));
        assert!(!ticket.claim(now, big_ticket, true));
        assert!(ticket.claim(now, big_ticket, false));
        assert!(!ticket.claim(now, big_ticket, false));
    }

    #[test]
    fn rejects_early_ambiguous_and_expired_tickets() {
        let now = Instant::now();
        let mut early = DispatchTicket::new(now);
        assert!(!early.claim(now, 12, false));
        early.submit(now, 12);
        assert!(!early.claim(now, 12, false));
        let mut ambiguous = DispatchTicket::new(now);
        ambiguous.submit(now, 13);
        ambiguous.submit(now, 14);
        assert!(!ambiguous.claim(now, 13, false));
        assert!(!ambiguous.claim(now, 14, false));
        let mut expired = DispatchTicket::new(now);
        expired.submit(now, 15);
        assert!(!expired.claim(now + Duration::from_secs(8), 15, false));
        let mut invalid = DispatchTicket::new(now);
        invalid.submit(now, 0x8000_0000);
        assert!(!invalid.claim(now, 0x8000_0000, false));
    }

    #[test]
    fn readback_cannot_be_replaced_by_another_shutter_before_it_finishes() {
        let now = Instant::now();
        let mut slot = None;
        assert!(PendingReadback::reserve(
            &mut slot,
            now,
            1,
            2,
            Some("address")
        ));
        assert!(!PendingReadback::reserve(&mut slot, now, 1, 2, None));
        assert_eq!(PendingReadback::take(&mut slot, now, 3), None);
        assert_eq!(
            PendingReadback::take(&mut slot, now, 2),
            Some(Some("address"))
        );
        assert!(PendingReadback::reserve(&mut slot, now, 1, 2, None));
        assert_eq!(PendingReadback::take(&mut slot, now, 2), Some(None));
        assert!(PendingReadback::reserve(
            &mut slot,
            now,
            1,
            2,
            Some("aborted")
        ));
        let later = now + SHOT_TIMEOUT;
        assert!(PendingReadback::reserve(
            &mut slot,
            later,
            1,
            2,
            Some("new shot")
        ));
        assert_eq!(
            PendingReadback::take(&mut slot, later, 2),
            Some(Some("new shot"))
        );
    }

    #[test]
    fn photo_vignette_preserves_zero_centre_and_alpha_and_darkens_corners_evenly() {
        let size = Size::new(12, 7).unwrap();
        let pixel = [0x00, 0x3c, 0x00, 0x3c, 0x00, 0x3c, 0x00, 0x38];
        let original = pixel.repeat(12 * 7);
        let mut zero = original.clone();
        apply_vignette(&mut zero, size, 0);
        assert_eq!(zero, original);

        let mut half = original.clone();
        apply_vignette(&mut half, size, 50);
        let mut striped = original.clone();
        let vignette = Vignette::new(size, 50);
        for (strip, rows) in striped.chunks_mut(3 * 12 * 8).enumerate() {
            vignette.apply_rows(strip * 3, rows);
        }
        assert_eq!(half, striped);
        let mut full = original;
        apply_vignette(&mut full, size, 100);
        let half = half.as_chunks::<8>().0;
        let full = full.as_chunks::<8>().0;
        for (x, y) in [(0, 0), (11, 0), (0, 6), (11, 6)] {
            assert_eq!(half[y * 12 + x], half[0]);
            assert_eq!(full[y * 12 + x], full[0]);
        }
        assert_eq!(full[3 * 12 + 6], pixel);
        let red = |pixel: &[u8; 8]| f16::from_le_bytes([pixel[0], pixel[1]]).to_f32();
        assert!(red(&full[0]) < red(&half[0]));
        assert!(red(&half[0]) < 1.0);
        assert!(full.iter().all(|p| p[6..] == pixel[6..]));
    }

    #[test]
    fn glyph_address_uses_the_stock_clamping_and_component_order() {
        assert_eq!(
            portal_glyphs([0x1234, 0xabcd, 0x123, 0, 0xabc, 9], 1),
            "2ABC23BCD234"
        );
        assert_eq!(
            portal_glyphs([0, 0, 0, 0, u16::MAX, 0], u16::MAX),
            "0FFF00000000"
        );
    }

    #[test]
    fn eye_pose_translates_all_four_lanes_and_rejects_invalid_input() {
        assert_eq!(std::mem::align_of::<Pose>(), 16);
        let pose = Pose([
            [1., 0., 0., 1.],
            [0., 1., 0., 2.],
            [0., 0., 1., 3.],
            [1., 2., 3., 4.],
        ]);
        let adjusted = pose.from_eye([0.125, -0.125, 0.125]).unwrap();
        assert_eq!(adjusted.0[3], [1.125, 1.875, 3.125, 4.25]);
        assert!(pose.from_eye([f32::NAN, 0., 0.]).is_none());
    }
}
