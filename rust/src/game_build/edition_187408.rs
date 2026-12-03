//! Native offsets and field positions for Windows build 187408.

pub(crate) mod capture {
    pub(crate) const SIZE_FN: usize = 0x187e4f0;
    pub(crate) const SHUTTER_FN: usize = 0x994bf0;
    pub(crate) const DRAW_FN: usize = 0x2dfe650;
    pub(crate) const SUBMIT_FN: usize = 0x187f780;
    pub(crate) const DISPATCH_FN: usize = 0x1907ee0;
    pub(crate) const SAVE_FN: usize = 0x995930;
    pub(crate) const READBACK_FN: usize = 0x2e50030;
    pub(crate) const SIZE_RETURN: usize = 0x9912f8;
    pub(crate) const PHOTO_RETURN: usize = 0x994f64;
    pub(crate) const BASE_RETURN: usize = 0x98c252;
    pub(crate) const SUBMIT_RETURN: usize = 0x2dfe87c;
    pub(crate) const READBACK_RETURN: usize = 0x995a0e;
    pub(crate) const STAGES: i32 = 0x384;
    pub(crate) const ENABLED: i32 = 0x387;
    pub(crate) const VARIABLES: i32 = 0x388;
    pub(crate) const INTEGER: i32 = 0x389;
    pub(crate) const FIND_STAGE: usize = 0x1c4190;
    pub(crate) const FIND_VARIABLE: usize = 0x1c4260;
    pub(crate) const STAGE_COUNT: usize = 0x1881710;
    pub(crate) const STAGE_GET: usize = 0x1881780;
    pub(crate) const STAGE_SET: usize = 0x1881820;
    pub(crate) const SET_LENS: usize = 0x188aa50;
    pub(crate) const RESOLVE: usize = 0x1885520;
    pub(crate) const ACQUIRE: usize = 0x1880830;
    pub(crate) const RESOURCE_READY: usize = 0x1880af0;
    pub(crate) const CAMERA_MODE: usize = 0x38f7a0;
    pub(crate) const TRANSFORM: usize = 0x1886c40;
    pub(crate) const PHOTO_CAMERA_NODE: usize = 0x930e08;
    pub(crate) const SCREENSHOT_QUEUE: usize = 0x33bc30;
    pub(crate) const SCREENSHOT_QUEUE_RETURN: usize = 0x99133c;
    pub(crate) const QUEUE_SCREENSHOT: usize = 0x2e03b70;
    pub(crate) const QUEUE_SCREENSHOT_RETURN: usize = 0x99136c;
    pub(crate) const UPDATE_SCREENSHOTS: usize = 0x2e041c0;
    pub(crate) const UPDATE_SCREENSHOTS_RETURN: usize = 0x33fd8c;
    pub(crate) const COMPACT_ADDRESS: usize = 0x16813e0;
    pub(crate) const PLANET_FOR_POINT: usize = 0x2c8d80;
    pub(crate) const GALAXY_NAME: usize = 0x1389280;
}

pub(crate) mod photo_ui {
    pub(crate) const SCENE_SLOT: usize = 0x6f76958;
    pub(crate) const MODE_SLOT: usize = 0x6efa860;
    pub(crate) const ALLOW_SLOT: usize = 0x5356b1b;
    pub(crate) const PHOTO_UI: usize = 0x87f9f0 + 0x1ef60;
    pub(crate) const STATE: usize = 0x9a4;
    pub(crate) const MENU_HIDDEN: usize = 0x9bd;
    pub(crate) const SCENE_OPTIONS: usize = 0x988;
    pub(crate) const INTEGER_OPTION_VTABLE: usize = 0x4b5d930;
    pub(crate) const PLAYER: usize = 0x72ce90;
    pub(crate) const MODEL: usize = 0x148;
    pub(crate) const UI_STATE_CHANGED: usize = 0x9919c0;
    pub(crate) const UI_UPDATE: usize = 0x990510;
    pub(crate) const RESET_PHOTO: usize = 0x992140;
    pub(crate) const OPEN_PHOTO: usize = 0x994930;
    pub(crate) const SELECT_MODEL: usize = 0x15551a0;
    pub(crate) const REFRESH_MODEL: usize = 0x1555530;
    pub(crate) const VR_HUD: usize = 0x8df7e0;
    pub(crate) const HUD_PANEL_SIZE: usize = 0x490;
    pub(crate) const HUD_ROOT_NODE: usize = 0x1c;
    pub(crate) const QUICK_MENU_PANEL: usize = 6;
    pub(crate) const HUD_PROJECTOR_NODE: usize = 0x24;
    pub(crate) const LEFT_WRIST_PROJECTOR_ROOT: usize = 0x4d2a0;
    pub(crate) const SET_LOCAL_POSE: usize = 0x18872e0;
    pub(crate) const SET_NODE_VISIBLE: usize = 0x1886450;
    pub(crate) const NODE_GRAPH: usize = 0x6f08f28;
    pub(crate) const LOCAL_POSES: usize = 0x48;
    pub(crate) const NODE_LINKS: usize = 0x70;
    pub(crate) const NODE_FLAGS: usize = 0x80;
    pub(crate) const NODE_SLOTS: usize = 0xe8;
    pub(crate) const NODE_GENERATIONS: usize = 0xf0;
    pub(crate) const PARENT_LINK: usize = 4;
    pub(crate) const NODE_LINK_SIZE: usize = 20;
}

pub(crate) mod photo_lens {
    pub(crate) const GROUPS: usize = 0x980;
    pub(crate) const ALLOCATE: usize = 0x2c96970;
    pub(crate) const EMPTY_STRING: usize = 0x4b17030;
    pub(crate) const CONSTRUCT_FLOAT: usize = 0x9c0b00;
    pub(crate) const FLOAT_VTABLE: usize = 0x4b5d8f0;
    pub(crate) const FORMAT_FLOAT: usize = 0x9c0200;
    pub(crate) const REFRESH_FLOAT: usize = 0x9c0ad0;
    pub(crate) const APPEND_OPTION: usize = 0x9c0f50;
    pub(crate) const GROW_GROUPS: usize = 0x9c32a0;
    pub(crate) const GROUP_CONSTRUCTOR_VTABLE: usize = 0x4b5cff8;
    pub(crate) const LENS_KEY: usize = 0x4b5e8f8;
}

pub(crate) mod settings_ui {
    pub(crate) const CAMERA_FOOTER_RETURN: usize = 0x6f7d92;
    pub(crate) const OPTIONS_FOOTER: usize = 0x1bd120;
    pub(crate) const STANDARD_FRONTEND: usize = 8;
    pub(crate) const OPTIONS_CHANGED: usize = 0x10;
    pub(crate) const SETTINGS_SECTION: usize = 0x1b9b30;
    pub(crate) const LIST_BEGIN: usize = 0x1baf60;
    pub(crate) const LIST_ITEM: usize = 0x1bb080;
    pub(crate) const LIST_END: usize = 0x1bb130;
    pub(crate) const SLIDER: usize = 0x1ba330;
    pub(crate) const TOGGLE: usize = 0x1b9ec0;
}

pub(crate) mod armour {
    pub(crate) const LOCAL_SLOT: usize = 0x4b23c80 + 0x30;
    pub(crate) const VR_QUERY: usize = 0x2df2f0;
    pub(crate) const CHEST_RETURN: usize = 0x1552637;
    pub(crate) const CHEST_NODE: usize = 0x4bbd058;
}

pub(crate) mod display {
    pub(crate) const TRANSITION_IMAGE: usize = 0x2e412c0;
    pub(crate) const FINALIZE_VR_RETURN: usize = 0x2cbbcab;
    pub(crate) const CURRENT_VR: usize = 0x1cbb30;
    pub(crate) const STEREO_EXTENT: usize = 0x18;
    pub(crate) const CURRENT_DEVICE: usize = 0x62c9530;
    pub(crate) const PHYSICAL_DEVICE: usize = 0x62c82b8;
    pub(crate) const DESTROY_IMAGE: usize = 0x62c7d80;
    pub(crate) const DESTROY_DEVICE: usize = 0x62c7fc0;
    pub(crate) const PARENT_CONTEXT: usize = 0x9e8;
    pub(crate) const COMMAND_BUFFER: usize = 0xaf8;
    pub(crate) const IMAGE_LAYOUTS: usize = 0x10;
}
