"""Convert virtual left-eye image coordinates into a Quest Touch tip aim."""

from math import atan2, cos, degrees, hypot, isfinite, radians, sin, sqrt

from set_test_hand import QUEST_TOUCH_TIP_PITCH


# Static tip component origins of the Quest 2 models used by photo_hands.cpp.
TIP_OFFSETS = {"left": (0.016694, -0.02522, 0.024687), "right": (-0.016694, -0.02522, 0.024687)}


def vector(values, size):
    if (not isinstance(values, (list, tuple)) or len(values) != size
            or not all(finite(value) for value in values)):
        raise ValueError(f"expected {size} finite coordinates")
    return values


def finite(value):
    if type(value) not in (int, float):
        return False
    try:
        return isfinite(value)
    except OverflowError:
        return False


def aim_at_pixel(geometry, image_size, pixel, depth, hand):
    width, height = vector(image_size, 2)
    x, y = vector(pixel, 2)
    if not (0 <= x < width and 0 <= y < height):
        raise ValueError("target pixel is outside the captured image")
    if not finite(depth) or depth <= 0:
        raise ValueError("depth_m must be a finite positive eye-space depth in meters")
    hands = geometry.get("hands", {})
    if hand not in hands:
        raise ValueError(f"{hand} controller pose unavailable in this frame")
    hand_x, hand_y, hand_z = vector(hands[hand], 3)
    left, right, top, bottom = vector(geometry.get("projection"), 4)
    if not (left < right and top < bottom):
        raise ValueError("invalid left-eye projection")
    matrix = geometry.get("eye_to_tracking")
    if not isinstance(matrix, list) or len(matrix) != 3:
        raise ValueError("left-eye pose unavailable in this frame")
    # OpenVR names the upper (+Y) tangent bottom. Image rows grow downward.
    local_point = ((left + (right - left) * (x / width)) * depth,
                   (bottom + (top - bottom) * (y / height)) * depth, -depth, 1.0)
    target = [sum(a * b for a, b in zip(vector(row, 4), local_point, strict=True)) for row in matrix]
    dx, dy, dz = (target[0] - hand_x, target[1] - hand_y, target[2] - hand_z)
    distance = hypot(dx, dy, dz)
    if not isfinite(distance):
        raise ValueError("target point is not finite")

    # Express the tip origin in the pointer's coordinates after applying the
    # same pitch compensation that set_test_hand.py uses for its body pose.
    offset_x, local_y, local_z = TIP_OFFSETS[hand]
    compensation = radians(-QUEST_TOUCH_TIP_PITCH)
    offset_y = local_y * cos(compensation) - local_z * sin(compensation)
    offset_z = local_y * sin(compensation) + local_z * cos(compensation)
    lateral = hypot(offset_x, offset_y)
    horizontal = hypot(dx, dz)
    if distance <= lateral or horizontal <= abs(offset_x):
        raise ValueError("target is too close to the controller axis to point with zero roll")
    # In pointer space the target has x/y equal to the tip offset, and z on
    # the forward branch. Pitch and yaw align that vector to the target.
    along = distance * sqrt((1 - lateral / distance) * (1 + lateral / distance))
    if along + offset_z <= 0:
        raise ValueError("target is too close to the tip to point forward")
    rear = horizontal * sqrt((1 - abs(offset_x) / horizontal) * (1 + abs(offset_x) / horizontal))
    yaw = degrees(atan2(-dx, -dz) - atan2(-offset_x, rear))
    pitch = degrees(atan2(dy, rear) - atan2(offset_y, along))
    return (yaw + 180) % 360 - 180, pitch
