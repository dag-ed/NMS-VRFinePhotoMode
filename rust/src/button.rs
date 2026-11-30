use serde::{Deserialize, Serialize};
use std::ffi::CStr;

#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutBinding {
    #[default]
    ControllerDefault,
    LeftQuickMenu,
    RightQuickMenu,
    LeftPauseMenu,
    RightPauseMenu,
}

impl ShortcutBinding {
    pub(crate) const CHOICES: [(Self, &'static CStr); 5] = [
        (Self::ControllerDefault, c"Controller default"),
        (Self::LeftQuickMenu, c"Left hand: Quick Menu"),
        (Self::RightQuickMenu, c"Right hand: Quick Menu"),
        (Self::LeftPauseMenu, c"Left hand: Pause Menu"),
        (Self::RightPauseMenu, c"Right hand: Pause Menu"),
    ];

    pub(crate) fn sources(self) -> Option<(&'static CStr, [&'static str; 2])> {
        let path = match self {
            Self::ControllerDefault => return None,
            Self::LeftQuickMenu | Self::LeftPauseMenu => c"/user/hand/left",
            Self::RightQuickMenu | Self::RightPauseMenu => c"/user/hand/right",
        };
        let actions = match self {
            Self::LeftQuickMenu | Self::RightQuickMenu => [
                "/actions/onfootcontrols/in/quick_menu",
                "/actions/shipcontrols/in/quick_menu",
            ],
            _ => [
                "/actions/onfootcontrols/in/pause_menu",
                "/actions/shipcontrols/in/pause_menu",
            ],
        };
        Some((path, actions))
    }
}

pub struct Binding {
    pub controller: &'static str,
    pub input_path: &'static str,
    pub on_foot: &'static str,
    pub in_ship: &'static str,
}

pub fn binding(controller: &str) -> Option<&'static Binding> {
    const BINDINGS: [Binding; 2] = [
        Binding {
            controller: "frame_controller",
            input_path: "/input/dpad_down",
            on_foot: "/actions/onfootcontrols/in/quick_menu",
            in_ship: "/actions/shipcontrols/in/quick_menu",
        },
        Binding {
            controller: "oculus_touch",
            input_path: "/input/y",
            on_foot: "/actions/onfootcontrols/in/pause_menu",
            in_ship: "/actions/shipcontrols/in/pause_menu",
        },
    ];
    BINDINGS
        .iter()
        .find(|binding| binding.controller == controller)
}

#[derive(Default)]
pub struct PhotoButton {
    started: u64,
    pub down: bool,
    pub menu: bool,
    pub changed: bool,
    pub interrupted: bool,
}

impl PhotoButton {
    pub fn interrupt(&mut self) {
        *self = Self {
            interrupted: true,
            ..Self::default()
        };
    }

    pub fn update(&mut self, pressed: bool, now: u64) -> bool {
        if self.interrupted {
            self.interrupted = pressed;
            return false;
        }
        let previous_menu = self.menu;
        self.menu = false;
        let mut photo = false;
        if pressed && !self.down {
            self.started = now;
        } else if self.down && !pressed {
            // Enter on release so the same press cannot activate a different
            // action after the native switch to the Photo Mode action set.
            if now.wrapping_sub(self.started) >= 550 {
                photo = true;
            } else {
                self.menu = true;
            }
        }
        self.down = pressed;
        self.changed = self.menu != previous_menu;
        photo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_pulses_once_and_hold_does_not_open_a_menu() {
        let mut button = PhotoButton::default();
        assert!(!button.update(true, 10));
        assert!(!button.update(false, 90));
        assert!(button.menu && button.changed);
        assert!(!button.update(false, 100));
        assert!(!button.menu && button.changed);
        assert!(!button.update(true, 200));
        assert!(!button.update(true, 749));
        assert!(!button.update(true, 750));
        assert!(!button.update(true, 1900));
        assert!(button.update(false, 2050));
        assert!(!button.update(false, 2100));
        assert!(!button.menu && !button.changed);
    }

    #[test]
    fn long_release_counts_as_hold_only_if_uninterrupted() {
        let mut button = PhotoButton::default();
        assert!(!button.update(true, 10));
        assert!(button.update(false, 750));
        assert!(!button.menu && !button.changed);
        assert!(!button.update(true, 900));
        button.interrupt();
        assert!(!button.update(true, 1400));
        assert!(!button.update(false, 1500));
        assert!(!button.interrupted && !button.menu && !button.changed);
        assert!(!button.update(true, 1600));
        assert!(!button.update(false, 1620));
        assert!(button.menu && button.changed);
    }

    #[test]
    fn bindings_keep_the_platform_specific_short_press() {
        let frame = binding("frame_controller").unwrap();
        assert_eq!(frame.input_path, "/input/dpad_down");
        assert!(frame.on_foot.ends_with("/quick_menu") && frame.in_ship.ends_with("/quick_menu"));
        let quest = binding("oculus_touch").unwrap();
        assert_eq!(quest.input_path, "/input/y");
        assert!(quest.on_foot.ends_with("/pause_menu") && quest.in_ship.ends_with("/pause_menu"));
        assert!(binding("unknown").is_none());
    }
}
