//! Native offsets and field positions for Windows build 186923.

pub(crate) mod capture {
    pub(crate) const SIZE_FN: usize = 0x187a870;
    pub(crate) const SHUTTER_FN: usize = 0x9915f0;
    pub(crate) const DRAW_FN: usize = 0x2dfa350;
    pub(crate) const SUBMIT_FN: usize = 0x187bb00;
    pub(crate) const DISPATCH_FN: usize = 0x1904310;
    pub(crate) const SAVE_FN: usize = 0x992330;
    pub(crate) const READBACK_FN: usize = 0x2e4bae0;
    pub(crate) const SIZE_RETURN: usize = 0x98dcf8;
    pub(crate) const PHOTO_RETURN: usize = 0x991964;
    pub(crate) const BASE_RETURN: usize = 0x988c52;
    pub(crate) const SUBMIT_RETURN: usize = 0x2dfa57c;
    pub(crate) const READBACK_RETURN: usize = 0x99240e;
    pub(crate) const STAGES: i32 = 0x384;
    pub(crate) const ENABLED: i32 = 0x387;
    pub(crate) const VARIABLES: i32 = 0x388;
    pub(crate) const INTEGER: i32 = 0x389;
    pub(crate) const FIND_STAGE: usize = 0x1c4090;
    pub(crate) const FIND_VARIABLE: usize = 0x1c4160;
    pub(crate) const STAGE_COUNT: usize = 0x187da90;
    pub(crate) const STAGE_GET: usize = 0x187db00;
    pub(crate) const STAGE_SET: usize = 0x187dba0;
    pub(crate) const SET_LENS: usize = 0x1886e80;
    pub(crate) const RESOLVE: usize = 0x1881950;
    pub(crate) const ACQUIRE: usize = 0x187cbb0;
    pub(crate) const RESOURCE_READY: usize = 0x187ce70;
    pub(crate) const CAMERA_MODE: usize = 0x38c680;
    pub(crate) const TRANSFORM: usize = 0x1883070;
    pub(crate) const PHOTO_CAMERA_NODE: usize = 0x930df8;
    pub(crate) const SCREENSHOT_QUEUE: usize = 0x33b460;
    pub(crate) const SCREENSHOT_QUEUE_RETURN: usize = 0x98dd3c;
    pub(crate) const QUEUE_SCREENSHOT: usize = 0x2dff870;
    pub(crate) const QUEUE_SCREENSHOT_RETURN: usize = 0x98dd6c;
    pub(crate) const UPDATE_SCREENSHOTS: usize = 0x2dffec0;
    pub(crate) const UPDATE_SCREENSHOTS_RETURN: usize = 0x33f5bc;
    pub(crate) const COMPACT_ADDRESS: usize = 0x167d820;
    pub(crate) const PLANET_FOR_POINT: usize = 0x2c8920;
    pub(crate) const GALAXY_NAME: usize = 0x1385aa0;
}

pub(crate) mod photo_ui {
    pub(crate) const SCENE_SLOT: usize = 0x6f71768;
    pub(crate) const MODE_SLOT: usize = 0x6ef5660;
    pub(crate) const ALLOW_SLOT: usize = 0x5351a5b;
    pub(crate) const PHOTO_UI: usize = 0x87f9e0 + 0x1ef60;
    pub(crate) const STATE: usize = 0x9a4;
    pub(crate) const MENU_HIDDEN: usize = 0x9bd;
    pub(crate) const SCENE_OPTIONS: usize = 0x988;
    pub(crate) const INTEGER_OPTION_VTABLE: usize = 0x4b58820;
    pub(crate) const PLAYER: usize = 0x72ce80;
    pub(crate) const MODEL: usize = 0x148;
    pub(crate) const UI_STATE_CHANGED: usize = 0x98e3c0;
    pub(crate) const UI_UPDATE: usize = 0x98cf10;
    pub(crate) const RESET_PHOTO: usize = 0x98eb40;
    pub(crate) const OPEN_PHOTO: usize = 0x991330;
    pub(crate) const SELECT_MODEL: usize = 0x15516a0;
    pub(crate) const REFRESH_MODEL: usize = 0x1551a30;
    pub(crate) const VR_HUD: usize = 0x8df7d0;
    pub(crate) const HUD_PANEL_SIZE: usize = 0x490;
    pub(crate) const HUD_ROOT_NODE: usize = 0x1c;
    pub(crate) const SET_LOCAL_POSE: usize = 0x1883710;
    pub(crate) const NODE_GRAPH: usize = 0x6f03d70;
    pub(crate) const LOCAL_POSES: usize = 0x48;
    pub(crate) const NODE_LINKS: usize = 0x70;
    pub(crate) const NODE_SLOTS: usize = 0xe8;
    pub(crate) const NODE_GENERATIONS: usize = 0xf0;
    pub(crate) const PARENT_LINK: usize = 4;
    pub(crate) const NODE_LINK_SIZE: usize = 20;
}

pub(crate) mod photo_lens {
    pub(crate) const GROUPS: usize = 0x980;
    pub(crate) const ALLOCATE: usize = 0x2c928d0;
    pub(crate) const EMPTY_STRING: usize = 0x4b11fb0;
    pub(crate) const CONSTRUCT_FLOAT: usize = 0x9bd590;
    pub(crate) const FLOAT_VTABLE: usize = 0x4b587e0;
    pub(crate) const REFRESH_FLOAT: usize = 0x9bd560;
    pub(crate) const APPEND_OPTION: usize = 0x9bd9e0;
    pub(crate) const GROW_GROUPS: usize = 0x9bfd30;
    pub(crate) const GROUP_CONSTRUCTOR_VTABLE: usize = 0x4b57d60;
    pub(crate) const LENS_KEY: usize = 0x4b597e8;
}

pub(crate) mod settings_ui {
    pub(crate) const CAMERA_FOOTER_RETURN: usize = 0x6f49b2;
    pub(crate) const OPTIONS_FOOTER: usize = 0x1bd080;
    pub(crate) const STANDARD_FRONTEND: usize = 8;
    pub(crate) const OPTIONS_CHANGED: usize = 0x10;
    pub(crate) const SETTINGS_SECTION: usize = 0x1b9a90;
    pub(crate) const LIST_BEGIN: usize = 0x1baec0;
    pub(crate) const LIST_ITEM: usize = 0x1bafe0;
    pub(crate) const LIST_END: usize = 0x1bb090;
    pub(crate) const SLIDER: usize = 0x1ba290;
    pub(crate) const TOGGLE: usize = 0x1b9e20;
}

pub(crate) mod armour {
    pub(crate) const LOCAL_SLOT: usize = 0x4b1ec78 + 0x30;
    pub(crate) const VR_QUERY: usize = 0x2debf0;
    pub(crate) const CHEST_RETURN: usize = 0x154eb37;
    pub(crate) const CHEST_NODE: usize = 0x4bb7fa8;
}

pub(crate) mod display {
    pub(crate) const TRANSITION_IMAGE: usize = 0x2e3cd60;
    pub(crate) const FINALIZE_VR_RETURN: usize = 0x2cb7c0b;
    pub(crate) const CURRENT_VR: usize = 0x1cba30;
    pub(crate) const STEREO_EXTENT: usize = 0x18;
    pub(crate) const CURRENT_DEVICE: usize = 0x62c4428;
    pub(crate) const PHYSICAL_DEVICE: usize = 0x62c3188;
    pub(crate) const DESTROY_IMAGE: usize = 0x62c2c50;
    pub(crate) const DESTROY_DEVICE: usize = 0x62c2e90;
    pub(crate) const PARENT_CONTEXT: usize = 0x9e8;
    pub(crate) const COMMAND_BUFFER: usize = 0xaf8;
    pub(crate) const IMAGE_LAYOUTS: usize = 0x10;
}
