"""Resource name shared by the Steam launcher and the photo camera."""

BASE_THUMBNAIL = "PIPELINES/NMSVR_BASE_THUMBNAIL.BIN"
BASE_SIZE = (640, 360)


def resource_name(width, height):
    return f"PIPELINES/NMSVR_PHOTO_{width}X{height}.BIN"
