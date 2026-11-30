use std::time::{Duration, Instant};

use crate::settings::Size;

const MAX_SIDE: u32 = 640;
const INTERVAL: Duration = Duration::from_millis(300);

pub(crate) fn preview_size(photo: Size) -> Size {
    let longest = photo.width().max(photo.height());
    if longest <= MAX_SIDE {
        return photo;
    }
    let scale = |side: u32| (side * MAX_SIDE + longest / 2).div_euclid(longest).max(1);
    Size::new(scale(photo.width()), scale(photo.height())).expect("bounded preview dimensions")
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PreviewId(pub(crate) u64);

pub(crate) struct Schedule<K> {
    last: Option<K>,
    next: Option<Instant>,
    sequence: u64,
    job: Option<(PreviewId, bool)>,
}

impl<K> Default for Schedule<K> {
    fn default() -> Self {
        Self {
            last: None,
            next: None,
            sequence: 0,
            job: None,
        }
    }
}

impl<K: PartialEq> Schedule<K> {
    pub(crate) fn ready(&self, now: Instant) -> bool {
        self.job.is_none() && self.next.is_none_or(|next| now >= next)
    }

    pub(crate) fn start(&mut self, now: Instant, view: K) -> Option<PreviewId> {
        if !self.ready(now) || self.last.as_ref() == Some(&view) {
            return None;
        }
        self.last = Some(view);
        self.next = Some(now + INTERVAL);
        self.sequence = self.sequence.wrapping_add(1);
        let id = PreviewId(self.sequence);
        self.job = Some((id, true));
        Some(id)
    }

    pub(crate) fn accepts(&self, id: PreviewId) -> bool {
        self.job == Some((id, true))
    }

    pub(crate) fn finish(&mut self, id: PreviewId, success: bool) -> bool {
        let Some((current, visible)) = self.job else {
            return false;
        };
        if current != id {
            return false;
        }
        self.job = None;
        if !success {
            self.last = None;
        }
        visible && success
    }

    pub(crate) fn close(&mut self) {
        self.last = None;
        self.next = None;
        if let Some((_, visible)) = &mut self.job {
            *visible = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn preview_coalesces_changes_without_queueing_old_views() {
        let now = Instant::now();
        let mut time = Schedule::default();
        let first = time.start(now, 1).unwrap();
        assert!(time.start(now + INTERVAL, 2).is_none());
        assert!(time.finish(first, true));
        assert!(time.start(now + INTERVAL / 2, 2).is_none());
        assert!(time.start(now + INTERVAL, 1).is_none());
        let latest = time.start(now + INTERVAL, 3).unwrap();
        assert_ne!(first, latest);
        assert!(time.finish(latest, true));
        assert!(time.start(now + INTERVAL * 2, 3).is_none());
    }

    #[test]
    fn closing_drops_late_images_and_waits_for_the_in_flight_draw() {
        let now = Instant::now();
        let mut time = Schedule::default();
        let first = time.start(now, 1).unwrap();
        time.close();
        assert!(time.start(now + INTERVAL, 1).is_none());
        assert!(!time.finish(first, true));
        let next = time.start(now + INTERVAL, 1).unwrap();
        assert!(!time.finish(first, true));
        assert!(time.finish(next, true));
    }
}
