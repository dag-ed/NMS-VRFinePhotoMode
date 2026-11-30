use std::time::{Duration, Instant};

use crate::settings::Size;

const MAX_SIDE: u32 = 640;
// Twelve glyph cells, two margins and room for the outline.
const ADDRESS_PIXELS: u32 = 16;
const INTERVAL: Duration = Duration::from_millis(300);
const STATIONARY_REFRESH: Duration = Duration::from_millis(1200);

pub(crate) fn preview_size(photo: Size) -> Size {
    let longest = photo.width().max(photo.height());
    if longest <= MAX_SIDE {
        return photo;
    }
    let scale = |side: u32| {
        (side * MAX_SIDE + longest / 2)
            .div_euclid(longest)
            .max(side.min(ADDRESS_PIXELS))
    };
    Size::new(scale(photo.width()), scale(photo.height())).expect("bounded preview dimensions")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PreviewId(pub(crate) u64);

pub(crate) struct Schedule<K> {
    shown: Option<(K, Instant)>,
    next: Option<Instant>,
    sequence: u64,
    job: Option<Pending<K>>,
}

struct Pending<K> {
    id: PreviewId,
    view: K,
    started: Instant,
    visible: bool,
}

impl<K> Default for Schedule<K> {
    fn default() -> Self {
        Self {
            shown: None,
            next: None,
            sequence: 0,
            job: None,
        }
    }
}

impl<K: PartialEq> Schedule<K> {
    pub(crate) fn sample(&mut self, now: Instant) -> bool {
        if self.job.is_some() || self.next.is_some_and(|next| now < next) {
            return false;
        }
        self.next = Some(now + INTERVAL);
        true
    }

    pub(crate) fn needs_draw(&self, now: Instant, view: &K) -> bool {
        self.job.is_none()
            && self
                .shown
                .as_ref()
                .is_none_or(|(shown, since)| shown != view || now >= *since + STATIONARY_REFRESH)
    }

    pub(crate) fn start(&mut self, now: Instant, view: K) -> Option<PreviewId> {
        if !self.needs_draw(now, &view) {
            return None;
        }
        self.sequence = self.sequence.wrapping_add(1);
        let id = PreviewId(self.sequence);
        self.job = Some(Pending {
            id,
            view,
            started: now,
            visible: true,
        });
        Some(id)
    }

    pub(crate) fn accepts(&self, id: PreviewId) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.id == id && job.visible)
    }

    pub(crate) fn finish(&mut self, id: PreviewId, success: bool) -> bool {
        if self.job.as_ref().is_none_or(|job| job.id != id) {
            return false;
        }
        let pending = self.job.take().unwrap();
        if pending.visible && success {
            self.shown = Some((pending.view, pending.started));
            return true;
        }
        false
    }

    pub(crate) fn close(&mut self) {
        self.shown = None;
        if let Some(job) = &mut self.job {
            job.visible = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attempt<K: PartialEq>(
        schedule: &mut Schedule<K>,
        now: Instant,
        view: K,
    ) -> Option<PreviewId> {
        schedule
            .sample(now)
            .then(|| schedule.start(now, view))
            .flatten()
    }

    #[test]
    fn preview_dimensions_are_bounded_and_keep_the_source_aspect() {
        assert_eq!(
            preview_size(Size::new(2560, 1440).unwrap()),
            Size::new(640, 360).unwrap()
        );
        assert_eq!(
            preview_size(Size::new(1080, 1920).unwrap()),
            Size::new(360, 640).unwrap()
        );
        assert_eq!(
            preview_size(Size::new(160, 90).unwrap()),
            Size::new(160, 90).unwrap()
        );
        let photo = Size::new(2101, 1291).unwrap();
        let preview = preview_size(photo);
        assert_eq!(preview.width(), 640);
        assert!((preview.height() as f32 - 640.0 / photo.aspect()).abs() <= 0.5);
    }

    #[test]
    fn very_thin_photos_retain_enough_raster_pixels_for_the_address() {
        assert_eq!(
            preview_size(Size::new(48, 8192).unwrap()),
            Size::new(16, 640).unwrap(),
        );
        assert_eq!(
            preview_size(Size::new(8192, 10).unwrap()),
            Size::new(640, 10).unwrap(),
        );
    }

    #[test]
    fn preview_coalesces_changes_without_queueing_old_views() {
        let now = Instant::now();
        let mut time = Schedule::default();
        let first = attempt(&mut time, now, 1).unwrap();
        assert!(attempt(&mut time, now + INTERVAL, 2).is_none());
        assert!(time.finish(first, true));
        assert!(attempt(&mut time, now + INTERVAL / 2, 2).is_none());
        assert!(attempt(&mut time, now + INTERVAL, 1).is_none());
        let latest = attempt(&mut time, now + INTERVAL * 2, 3).unwrap();
        assert_ne!(first, latest);
        assert!(time.finish(latest, true));
        assert!(attempt(&mut time, now + INTERVAL * 3, 3).is_none());
    }

    #[test]
    fn closing_drops_late_images_and_waits_for_the_in_flight_draw() {
        let now = Instant::now();
        let mut time = Schedule::default();
        let first = attempt(&mut time, now, 1).unwrap();
        time.close();
        assert!(attempt(&mut time, now + INTERVAL, 1).is_none());
        assert!(!time.finish(first, true));
        let next = attempt(&mut time, now + INTERVAL, 1).unwrap();
        assert!(!time.finish(first, true));
        assert!(time.finish(next, true));
    }

    #[test]
    fn toggling_preview_does_not_bypass_the_sampling_interval() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        let old = attempt(&mut schedule, now, 1).unwrap();
        assert!(schedule.finish(old, true));
        schedule.close();
        assert!(attempt(&mut schedule, now + INTERVAL / 2, 1).is_none());
        assert!(attempt(&mut schedule, now + INTERVAL, 1).is_some());
    }

    #[test]
    fn a_stationary_camera_refreshes_stock_scene_effects() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        let first = attempt(&mut schedule, now, "same pose and lens").unwrap();
        assert!(schedule.finish(first, true));
        assert!(attempt(&mut schedule, now + INTERVAL, "same pose and lens").is_none());
        assert!(attempt(&mut schedule, now + INTERVAL * 4, "same pose and lens").is_some());
    }

    #[test]
    fn unchanged_and_unavailable_frames_also_throttle_native_sampling() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        let first = attempt(&mut schedule, now, 1).unwrap();
        assert!(schedule.finish(first, true));
        assert!(attempt(&mut schedule, now + INTERVAL, 1).is_none());
        assert!(!schedule.sample(now + INTERVAL + Duration::from_millis(1)));
        assert!(schedule.sample(now + INTERVAL * 2));
        // No camera or pipeline was ready for this sample.
        assert!(!schedule.sample(now + INTERVAL * 2 + Duration::from_millis(1)));
    }

    #[test]
    fn returning_to_the_starting_pose_can_replace_an_intermediate_frame() {
        let now = Instant::now();
        let mut schedule = Schedule::default();
        let old = attempt(&mut schedule, now, 1).unwrap();
        assert!(schedule.finish(old, true));
        let moved = attempt(&mut schedule, now + INTERVAL, 2).unwrap();
        assert!(attempt(&mut schedule, now + INTERVAL * 2, 1).is_none());
        assert!(schedule.finish(moved, true));
        assert!(attempt(&mut schedule, now + INTERVAL * 2, 1).is_some());
    }
}
