use crate::{photo_lens::ROLL_RANGE, settings::PHOTO_FOV_RANGE};

const FRAME_DISTANCE: f32 = 2.0;
const PREVIEW_DISTANCE: f32 = 1.45;

#[derive(Clone, Copy)]
pub(crate) struct Eye {
    pub to_head: [[f32; 4]; 3],
    pub tangents: [f32; 4],
}

impl Eye {
    pub(crate) fn valid(self) -> bool {
        let [left, right, top, bottom] = self.tangents;
        left < right
            && top < bottom
            && self.tangents.iter().all(|value| value.is_finite())
            && self.to_head.iter().flatten().all(|value| value.is_finite())
            && self.origin().iter().all(|value| value.abs() <= 0.2)
    }

    fn origin(self) -> [f32; 3] {
        self.to_head.map(|row| row[3])
    }

    fn project(self, point: [f32; 3]) -> Option<[f32; 4]> {
        let offset: [f32; 3] = std::array::from_fn(|i| point[i] - self.to_head[i][3]);
        let [x, y, z] = std::array::from_fn(|column| {
            (0..3)
                .map(|row| self.to_head[row][column] * offset[row])
                .sum::<f32>()
        });
        let [left, right, top, bottom] = self.tangents;
        let distance = -z;
        if distance <= 0.02 || left >= right || top >= bottom {
            return None;
        }
        let clip = [
            (2.0 * x - (left + right) * distance) / (right - left),
            // OpenVR's positive bottom tangent describes the upper (+Y)
            // edge. Flip the projected Y and its offset for Vulkan.
            ((top + bottom) * distance - 2.0 * y) / (bottom - top),
            distance * 0.5,
            distance,
        ];
        clip.iter().all(|value| value.is_finite()).then_some(clip)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Frame {
    pub fov: f32,
    pub aspect: f32,
    pub roll: f32,
}

type Corners = [[f32; 4]; 4];

fn rectangle(eye: Eye, center: [f32; 3], width: f32, height: f32, roll: f32) -> Option<Corners> {
    let (sin, cos) = roll.to_radians().sin_cos();
    let mut result = [[0.0; 4]; 4];
    for (corner, [x, y]) in result.iter_mut().zip([
        [-width, height],
        [width, height],
        [width, -height],
        [-width, -height],
    ]) {
        *corner = eye.project([
            center[0] + cos * x - sin * y,
            center[1] + sin * x + cos * y,
            center[2],
        ])?;
    }
    Some(result)
}

impl Frame {
    pub(crate) fn vertices(self, eye: Eye) -> Option<[[f32; 4]; 8]> {
        if !PHOTO_FOV_RANGE.contains(&self.fov)
            || !ROLL_RANGE.contains(&self.roll)
            || !self.aspect.is_finite()
            || self.aspect <= 0.0
        {
            return None;
        }
        // Project the same photo rays from each eye. Sharing a finite
        // target in head space would add disparity even for distant subjects.
        let [x, y, z] = eye.origin();
        let center = [x, y, z - FRAME_DISTANCE];
        let half_height = FRAME_DISTANCE * (self.fov.to_radians() * 0.5).tan();
        let half_width = half_height * self.aspect;
        let border = (half_height * 0.009).min(half_width * 0.3);
        let outer = rectangle(eye, center, half_width, half_height, self.roll)?;
        let inner = rectangle(
            eye,
            center,
            half_width - border,
            half_height - border,
            self.roll,
        )?;
        Some(std::array::from_fn(|index| {
            if index < 4 {
                outer[index]
            } else {
                inner[index - 4]
            }
        }))
    }
}

pub(crate) fn preview(aspect: f32, roll: f32, eye: Eye) -> Option<Corners> {
    if !aspect.is_finite() || aspect <= 0.0 {
        return None;
    }
    let width = 0.78_f32.min(0.55 * aspect);
    rectangle(
        eye,
        [0.36, 0.12, -PREVIEW_DISTANCE],
        width * 0.5,
        width / aspect * 0.5,
        roll,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eye(x: f32) -> Eye {
        Eye {
            to_head: [
                [1.0, 0.0, 0.0, x],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ],
            tangents: [-1.0, 1.0, -1.0, 1.0],
        }
    }

    fn ndc(clip: [f32; 4]) -> [f32; 2] {
        [clip[0] / clip[3], clip[1] / clip[3]]
    }

    #[test]
    fn asymmetric_eye_keeps_the_optical_axis_at_its_actual_image_position() {
        let mut eye = eye(0.0);
        eye.tangents = [-0.7, 1.2, -1.2, 0.8];
        let [axis_x, axis_y] = ndc(eye.project([0.0, 0.0, -1.0]).unwrap());
        assert!((axis_x + 0.5 / 1.9).abs() < 1e-5);
        assert!((axis_y + 0.2).abs() < 1e-5);
        let upper = ndc(eye.project([0.0, 0.8, -1.0]).unwrap());
        let lower = ndc(eye.project([0.0, -1.2, -1.0]).unwrap());
        assert!((upper[1] + 1.0).abs() < 1e-5);
        assert!((lower[1] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn guide_uses_the_same_photo_rays_from_either_eye() {
        let guide = Frame {
            fov: 45.0,
            aspect: 16.0 / 9.0,
            roll: 0.0,
        };
        let left = guide.vertices(eye(-0.032)).unwrap();
        let right = guide.vertices(eye(0.032)).unwrap();
        let [x, y] = ndc(left[0]);
        assert!((x + (22.5f32.to_radians()).tan() * guide.aspect).abs() < 1e-5);
        assert!((y + (22.5f32.to_radians()).tan()).abs() < 1e-5);
        for (left, right) in left.into_iter().zip(right) {
            let actual = ndc(left);
            let other_eye = ndc(right);
            assert!((actual[0] - other_eye[0]).abs() < 1e-5);
            assert!((actual[1] - other_eye[1]).abs() < 1e-5);
        }
        assert!(ndc(left[4])[0] > x && ndc(left[4])[1] > y);
    }

    #[test]
    fn roll_rotates_the_frame_about_the_photographic_axis() {
        let mut guide = Frame {
            fov: 45.0,
            aspect: 2.0,
            roll: 0.0,
        };
        let start = guide.vertices(eye(0.0)).unwrap();
        guide.roll = 90.0;
        let rolled = guide.vertices(eye(0.0)).unwrap();
        let [x, y] = ndc(start[0]);
        let [rx, ry] = ndc(rolled[0]);
        assert!((rx - y).abs() < 1e-5 && (ry + x).abs() < 1e-5);
    }

    #[test]
    fn preview_plane_preserves_aspect_and_reads_with_asymmetric_projection() {
        let mut left = eye(-0.032);
        left.tangents = [-0.8, 1.1, -0.9, 1.0];
        let quad = preview(16.0 / 9.0, 0.0, left).unwrap();
        let [x0, y0] = ndc(quad[0]);
        let [x1, y1] = ndc(quad[2]);
        assert!(((x1 - x0) / (y1 - y0) - 16.0 / 9.0).abs() < 1e-5);
        assert!(x0 < x1 && y0 < y1);
        assert!(preview(f32::INFINITY, 0.0, left).is_none());
    }

    #[test]
    fn preview_rotates_with_the_frame_and_keeps_its_center() {
        let eye = eye(0.0);
        let upright = preview(16.0 / 9.0, 0.0, eye).unwrap();
        let [x0, y0] = ndc(upright[0]);
        let [x1, y1] = ndc(upright[2]);
        let [cx, cy] = [(x0 + x1) * 0.5, (y0 + y1) * 0.5];
        for (roll, direction) in [(90.0, 1.0), (-90.0, -1.0)] {
            let quad = preview(16.0 / 9.0, roll, eye).unwrap();
            let [x, y] = ndc(quad[0]);
            let [opposite_x, opposite_y] = ndc(quad[2]);
            assert!((x - cx - direction * (y0 - cy)).abs() < 1e-5);
            assert!((y - cy + direction * (x0 - cx)).abs() < 1e-5);
            assert!(((x + opposite_x) * 0.5 - cx).abs() < 1e-5);
            assert!(((y + opposite_y) * 0.5 - cy).abs() < 1e-5);
        }
    }
}
