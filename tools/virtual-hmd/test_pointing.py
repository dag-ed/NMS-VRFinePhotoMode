from math import cos, radians, sin, sqrt
from unittest import TestCase

from pointing import aim_at_pixel
from set_test_hand import QUEST_TOUCH_TIP_PITCH


GEOMETRY = {
    "projection": [-1.0, 1.0, -1.0, 1.0],
    "eye_to_tracking": [[1.0, 0.0, 0.0, -0.032], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
    "hands": {"right": [0.18, -0.15, -0.30], "left": [-0.18, -0.15, -0.30]},
}


class PointingGeometryTests(TestCase):
    def verify_ray(self, hand, target, aim):
        yaw, pitch = map(radians, aim)
        body = pitch - radians(QUEST_TOUCH_TIP_PITCH)
        # Project the actual model tip and its forward ray through the target.
        offset_x = -0.016694 if hand == "right" else 0.016694
        offset_y, offset_z = -0.02522, 0.024687
        vertical = offset_y * cos(body) - offset_z * sin(body)
        forward = offset_y * sin(body) + offset_z * cos(body)
        offset = (offset_x * cos(yaw) + forward * sin(yaw), vertical,
                  -offset_x * sin(yaw) + forward * cos(yaw))
        origin = [a + b for a, b in zip(GEOMETRY["hands"][hand], offset, strict=True)]
        unit = (-sin(yaw) * cos(pitch), sin(pitch), -cos(yaw) * cos(pitch))
        offset = [a - b for a, b in zip(target, origin, strict=True)]
        along = sum(a * b for a, b in zip(unit, offset, strict=True))
        self.assertGreater(along, 0)
        self.assertLess(sqrt(sum((a - along * b)**2 for a, b in zip(offset, unit, strict=True))), 1e-4)

    def test_near_target_needs_more_parallax_for_each_hand(self):
        near_right = aim_at_pixel(GEOMETRY, (800, 600), (400, 300), 0.65, "right")
        far_right = aim_at_pixel(GEOMETRY, (800, 600), (400, 300), 3, "right")
        near_left = aim_at_pixel(GEOMETRY, (800, 600), (400, 300), 0.65, "left")
        self.assertGreater(near_right[0], far_right[0])
        self.assertLess(near_left[0], 0)
        self.verify_ray("right", (-0.032, 0, -0.65), near_right)
        self.verify_ray("right", (-0.032, 0, -3), far_right)
        self.verify_ray("left", (-0.032, 0, -0.65), near_left)

    def test_uses_rotated_eye_and_asymmetric_projection_at_pixel(self):
        geometry = GEOMETRY | {"projection": [-0.8, 1.2, -0.5, 1.0],
                               "eye_to_tracking": [[0, 0, 1, 0.1], [0, 1, 0, 0.2], [-1, 0, 0, 0.3]]}
        result = aim_at_pixel(geometry, (800, 600), (200, 120), 1.5, "right")
        # At 20% of the image height, the ray is 20% of the way from
        # OpenVR's +Y edge (+1.0) to its -Y edge (-0.5).
        self.verify_ray("right", (-1.4, 1.25, 0.75), result)

    def test_rejects_outside_pixels_and_unavailable_hand(self):
        with self.assertRaisesRegex(ValueError, "outside"):
            aim_at_pixel(GEOMETRY, (800, 600), (800, 3), 1.0, "right")
        with self.assertRaisesRegex(ValueError, "pose unavailable"):
            aim_at_pixel(GEOMETRY | {"hands": {}}, (800, 600), (400, 300), 1.0, "right")
