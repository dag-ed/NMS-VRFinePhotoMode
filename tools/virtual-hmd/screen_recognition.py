"""Recognize the foreground screen in a virtual No Man's Sky headset."""

import unicodedata


STATES = {
    "mod_warning": "the game's MOD warning on black",
    "title": "the game's title screen with the Play and Multiplayer tiles",
    "save_select": "the game's save slot selector",
    "game_mode_select": "the game mode selection grid",
    "steamvr_dashboard": "the SteamVR dashboard is in front of the game, including the curved panel and controllers",
    "game_pause_menu": "the regular game menu over the live landscape, including mission or pause pages",
    "photo_move": "Photo Mode displaying the framing guide or camera controls, with the effects settings panel closed",
    "photo_editor": "Photo Mode with an open effects settings panel. Look for a vertical list of setting labels and "
                    "values such as time, vignette, and filter over the scene. The framing guide may still be visible.",
    "gameplay": "ordinary in-world gameplay with no menu or Photo Mode guide",
    "unknown": "the screenshot does not contain enough evidence",
}

OCR_SCREEN_MARKERS = (
    ("steamvr_dashboard", ("ゲームを再開", "resumegame")),
    ("mod_warning", ("modwarning", "mod使用警告")),
    ("game_mode_select", ("ゲームモードを選択",)),
    ("save_select", ("セーブデータを選択", "セープデータを選択")),
    ("title", ("最新情報とアップデート情報",)),
)


def normalized(text):
    return "".join(unicodedata.normalize("NFKC", text).casefold().split())


def recognize(lines, image, decide=None):
    text = "\n".join(normalized(line["text"]) for line in lines)
    for state, markers in OCR_SCREEN_MARKERS:
        if any(marker in text for marker in markers):
            return {"state": state, "source": "ocr"}
    if "メインミッション" in text and ("サブミッション" in text or "サプミッション" in text):
        return {"state": "game_pause_menu", "source": "ocr"}
    if decide is not None and image:
        try:
            return decide(image)
        except ValueError as error:
            return {"state": "unknown", "source": "decisions", "error": str(error)}
    return {"state": "unknown", "source": "ocr"}
