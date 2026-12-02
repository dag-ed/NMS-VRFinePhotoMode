use crate::{
    capture::Pose,
    game_build::edition_187408::{
        capture::{PHOTO_CAMERA_NODE, TRANSFORM},
        photo_ui::{
            HUD_PANEL_SIZE, HUD_PROJECTOR_NODE, HUD_ROOT_NODE, LEFT_WRIST_PROJECTOR_ROOT,
            LOCAL_POSES, NODE_FLAGS, NODE_GENERATIONS, NODE_GRAPH, NODE_LINK_SIZE, NODE_LINKS,
            NODE_SLOTS, PARENT_LINK, QUICK_MENU_PANEL, SET_LOCAL_POSE, SET_NODE_VISIBLE, VR_HUD,
        },
    },
    memory,
};

#[derive(Default)]
pub(crate) struct Follow {
    entry: Option<Pose>,
    editor: EditorView,
    panels: [Option<Panel>; 2],
}

#[derive(Default)]
enum EditorView {
    #[default]
    Closed,
    Waiting,
    Fixed(Pose),
}

impl EditorView {
    fn set_mode(&mut self, editing: bool, opening_view: Option<Pose>) -> bool {
        if !editing {
            return !matches!(std::mem::take(self), Self::Closed);
        }
        if !matches!(self, Self::Fixed(_)) {
            *self = opening_view
                .filter(|pose| camera_basis(*pose))
                .map_or(Self::Waiting, Self::Fixed);
        }
        false
    }

    fn fixed(&self) -> Option<Pose> {
        match self {
            Self::Fixed(view) => Some(*view),
            _ => None,
        }
    }
}

struct Panel {
    node: u32,
    stock_local: Pose,
    anchor: MenuAnchor,
    written: Option<Pose>,
}

// The launcher texture and the left-hand projection frame are separate trees.
const WRIST_NODES: [usize; 2] = [
    QUICK_MENU_PANEL * HUD_PANEL_SIZE + HUD_PROJECTOR_NODE,
    LEFT_WRIST_PROJECTOR_ROOT,
];

type WristVisibility = [Option<(u32, bool)>; WRIST_NODES.len()];

#[derive(Default)]
pub(crate) struct WristMenu {
    hidden: [Option<u32>; WRIST_NODES.len()],
}

impl WristMenu {
    fn hide_candidates(&mut self, current: WristVisibility) -> [Option<u32>; WRIST_NODES.len()] {
        std::array::from_fn(|index| {
            let (node, visible) = current[index]?;
            let hidden = &mut self.hidden[index];
            if *hidden != Some(node) {
                *hidden = None;
            }
            if visible {
                *hidden = Some(node);
                return Some(node);
            }
            None
        })
    }

    fn restore_candidates(&mut self, current: WristVisibility) -> [Option<u32>; WRIST_NODES.len()] {
        let hidden = std::mem::take(&mut self.hidden);
        std::array::from_fn(|index| {
            hidden[index].filter(|node| current[index] == Some((*node, false)))
        })
    }

    pub(crate) fn hide(&mut self, base: usize, scene: usize) {
        let nodes = WRIST_NODES.map(|offset| node_visibility(base, scene + VR_HUD + offset));
        for node in self.hide_candidates(nodes).into_iter().flatten() {
            set_node_visible(base, node, false);
        }
    }

    pub(crate) fn restore(&mut self, base: usize, scene: usize) {
        let nodes = WRIST_NODES.map(|offset| node_visibility(base, scene + VR_HUD + offset));
        for node in self.restore_candidates(nodes).into_iter().flatten() {
            set_node_visible(base, node, true);
        }
    }
}

fn node_visibility(base: usize, address: usize) -> Option<(u32, bool)> {
    let node = node_at(address)?;
    let (graph, slot) = node_slot(base, node)?;
    let flags = pointer(graph + NODE_FLAGS)?;
    let flag = memory::read::<1>((flags + slot) as *const u8).ok()?[0];
    Some((node, flag & 1 != 0))
}

fn set_node_visible(base: usize, node: u32, visible: bool) {
    type SetVisible = unsafe extern "system" fn(u32, u8);
    // The UI thread uses the stock setter, which validates the node generation
    // and updates visibility along with the engine's hide-side invalidation.
    let set: SetVisible = unsafe { std::mem::transmute(base + SET_NODE_VISIBLE) };
    unsafe { set(node, visible.into()) };
}

type GetPose = unsafe extern "system" fn(u32, *mut Pose);
type SetPose = unsafe extern "system" fn(u32, *const Pose);

impl Follow {
    pub(crate) fn change_mode(
        &mut self,
        base: usize,
        scene: usize,
        editing: bool,
        opening_view: Option<Pose>,
    ) {
        if self.editor.set_mode(editing, opening_view) {
            self.restore(base, scene);
        }
    }

    /// These nodes are the world-space roots assigned by the supported
    /// APPVIEW UI update to the primary and secondary VR menus.
    pub(crate) fn update(&mut self, base: usize, scene: usize, editing: bool, visible: bool) {
        self.change_mode(base, scene, editing, None);
        let waiting = matches!(self.editor, EditorView::Waiting);
        if !visible && !waiting && self.panels.iter().all(Option::is_some) {
            return;
        }
        let camera = (self.entry.is_none() || waiting)
            .then(|| camera_pose(base, scene))
            .flatten();
        if self.entry.is_none() {
            let Some(camera) = camera else { return };
            let nearby = menu_node(scene, 0)
                .and_then(|node| world_pose(base, node))
                .is_some_and(|pose| {
                    (0..3)
                        .map(|i| (pose.0[3][i] - camera.0[3][i]).powi(2))
                        .sum::<f32>()
                        < 64.0
                });
            // At entry the camera can still be in the outgoing origin.
            if !nearby {
                return;
            }
            self.entry = Some(camera);
        }
        let Some(entry) = self.entry else {
            return;
        };
        if waiting {
            self.editor.set_mode(true, camera);
        }
        let fixed = self.editor.fixed().filter(|_| visible);
        for (index, tracked) in self.panels.iter_mut().enumerate() {
            let Some(node) = menu_node(scene, index) else {
                continue;
            };
            let Some((current, parent)) = local_node_pose(base, node) else {
                continue;
            };
            if tracked.as_ref().is_none_or(|panel| panel.node != node) {
                *tracked = world_pose(base, node)
                    .and_then(|world| MenuAnchor::new(entry, world))
                    .map(|anchor| Panel {
                        node,
                        stock_local: current,
                        anchor,
                        written: None,
                    });
            }
            let Some(panel) = tracked else {
                continue;
            };
            if let Some(fixed) = fixed
                && let Some(world) = panel.anchor.at(fixed)
                && let Some(pose) = panel_in_parent(base, parent, world, current)
                && pose != current
            {
                if panel.written != Some(current) {
                    panel.stock_local = current;
                }
                write_pose(base, node, &pose);
                panel.written = Some(pose);
            }
        }
    }

    fn restore(&mut self, base: usize, scene: usize) {
        for (index, panel) in self.panels.iter_mut().enumerate() {
            let Some(panel) = panel else { continue };
            let Some(written) = panel.written.take() else {
                continue;
            };
            if Some(panel.node) == menu_node(scene, index)
                && local_node_pose(base, panel.node).is_some_and(|(pose, _)| pose == written)
            {
                write_pose(base, panel.node, &panel.stock_local);
            }
        }
    }

    pub(crate) fn exit(&mut self, base: usize, scene: usize) {
        self.restore(base, scene);
        *self = Self::default();
    }
}

pub(crate) fn camera_pose(base: usize, scene: usize) -> Option<Pose> {
    node_at(scene + PHOTO_CAMERA_NODE)
        .and_then(|node| world_pose(base, node))
        .filter(|pose| camera_basis(*pose))
}

#[cfg(test)]
mod wrist_tests {
    use super::*;

    #[test]
    fn tracks_the_launcher_texture_and_outline_independently() {
        let mut wrist = WristMenu::default();
        assert_eq!(
            wrist.hide_candidates([Some((7, true)), Some((19, true))]),
            [Some(7), Some(19)]
        );
        assert_eq!(
            wrist.hide_candidates([Some((7, false)), Some((19, false))]),
            [None, None]
        );
        assert_eq!(
            wrist.restore_candidates([Some((8, false)), Some((19, false))]),
            [None, Some(19)]
        );
        assert_eq!(
            wrist.hide_candidates([Some((7, false)), Some((20, true))]),
            [None, Some(20)]
        );
        assert_eq!(
            wrist.restore_candidates([Some((7, false)), Some((20, true))]),
            [None, None]
        );
    }

    #[test]
    fn restores_only_a_live_node_hidden_by_the_mod() {
        let mut wrist = WristMenu::default();
        assert_eq!(
            wrist.hide_candidates([Some((7, false)), Some((8, true))]),
            [None, Some(8)]
        );
        assert_eq!(
            wrist.hide_candidates([Some((7, false)), Some((8, false))]),
            [None, None]
        );
        assert_eq!(
            wrist.restore_candidates([Some((7, false)), Some((8, false))]),
            [None, Some(8)]
        );
        assert_eq!(
            wrist.hide_candidates([Some((9, true)), Some((10, true))]),
            [Some(9), Some(10)]
        );
        assert_eq!(wrist.restore_candidates([None, None]), [None, None]);
    }
}

fn menu_node(scene: usize, index: usize) -> Option<u32> {
    node_at(scene + VR_HUD + index * HUD_PANEL_SIZE + HUD_ROOT_NODE)
}

fn node_at(address: usize) -> Option<u32> {
    valid_node(u32::from_le_bytes(memory::read(address as *const u8).ok()?))
}

fn valid_node(node: u32) -> Option<u32> {
    (node >> 19 != 0 && node & 0x7ffff != 0x7ffff).then_some(node)
}

fn pointer(address: usize) -> Option<usize> {
    let pointer = usize::from_le_bytes(memory::read(address as *const u8).ok()?);
    (pointer != 0).then_some(pointer)
}

fn node_slot(base: usize, node: u32) -> Option<(usize, usize)> {
    let graph = pointer(base + NODE_GRAPH)?;
    let index = (node & 0x7ffff) as usize;
    let generations = pointer(graph + NODE_GENERATIONS)?;
    let generation = u16::from_le_bytes(memory::read((generations + index * 2) as *const u8).ok()?);
    if u32::from(generation) != node >> 19 {
        return None;
    }
    let slots = pointer(graph + NODE_SLOTS)?;
    let slot = i32::from_le_bytes(memory::read((slots + index * 4) as *const u8).ok()?);
    Some((graph, usize::try_from(slot).ok()?))
}

fn local_node_pose(base: usize, node: u32) -> Option<(Pose, Option<u32>)> {
    let (graph, slot) = node_slot(base, node)?;
    let locals = pointer(graph + LOCAL_POSES)?;
    let bytes = memory::read::<64>((locals + slot * 64) as *const u8).ok()?;
    let mut lanes = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|lane| f32::from_le_bytes(*lane));
    let local = Pose(std::array::from_fn(|_| {
        std::array::from_fn(|_| lanes.next().unwrap())
    }));
    let links = pointer(graph + NODE_LINKS)?;
    let parent = u32::from_le_bytes(
        memory::read((links + slot * NODE_LINK_SIZE + PARENT_LINK) as *const u8).ok()?,
    );
    finite_pose(local).then_some((local, valid_node(parent)))
}

fn world_pose(base: usize, node: u32) -> Option<Pose> {
    let mut pose = Pose([[0.0; 4]; 4]);
    // The matching getter validates the node generation before writing a
    // complete 16-byte aligned matrix. A stale handle leaves the buffer empty.
    let get: GetPose = unsafe { std::mem::transmute(base + TRANSFORM) };
    unsafe { get(node, &mut pose) };
    (finite_pose(pose) && pose.0[0][..3].iter().any(|value| *value != 0.0)).then_some(pose)
}

fn write_pose(base: usize, node: u32, pose: &Pose) {
    // Only used for a verified front-end owner during its UI-thread callback.
    let set: SetPose = unsafe { std::mem::transmute(base + SET_LOCAL_POSE) };
    unsafe { set(node, pose) };
}

fn panel_in_parent(base: usize, parent: Option<u32>, world: Pose, current: Pose) -> Option<Pose> {
    let parent = match parent {
        Some(node) => Some(world_pose(base, node)?),
        None => None,
    };
    local_pose(parent, world, current)
}

fn local_pose(parent: Option<Pose>, world: Pose, current: Pose) -> Option<Pose> {
    // The renderer combines three basis components, plus parent translation
    // for the position row. It computes its own fourth world lane.
    let mut local = world;
    if let Some(parent) = parent {
        let [a, b, c, offset] = parent.0.map(|row| row.map(f64::from));
        let cross = |a: [f64; 4], b: [f64; 4]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let cofactor = [cross(b, c), cross(c, a), cross(a, b)];
        let determinant: f64 = a.iter().zip(cofactor[0]).map(|(a, b)| a * b).sum();
        if !determinant.is_finite() || determinant.abs() < 1e-8 {
            return None;
        }
        for (i, row) in local.0.iter_mut().enumerate() {
            let xyz = std::array::from_fn::<_, 3, _>(|axis| {
                f64::from(row[axis]) - if i == 3 { offset[axis] } else { 0.0 }
            });
            for (destination, basis) in row.iter_mut().zip(cofactor) {
                let product: f64 = xyz.iter().zip(basis).map(|(a, b)| a * b).sum();
                *destination = (product / determinant) as f32;
            }
        }
    }
    for (row, original) in local.0.iter_mut().zip(current.0) {
        row[3] = original[3];
    }
    finite_pose(local).then_some(local)
}

pub(crate) struct MenuAnchor(Pose);

impl MenuAnchor {
    pub(crate) fn new(camera: Pose, menu: Pose) -> Option<Self> {
        if !camera_basis(camera) || !finite_pose(menu) {
            return None;
        }
        let local = std::array::from_fn(|row| {
            let xyz = std::array::from_fn(|axis| {
                menu.0[row][axis] - if row == 3 { camera.0[3][axis] } else { 0.0 }
            });
            let local = std::array::from_fn(|axis| dot(xyz, camera.0[axis]));
            let lane = f64::from(menu.0[row][3]) - project(local, camera, row, 3);
            [local[0], local[1], local[2], lane as f32]
        });
        Some(Self(Pose(local)))
    }

    pub(crate) fn at(&self, camera: Pose) -> Option<Pose> {
        if !camera_basis(camera) {
            return None;
        }
        let world = std::array::from_fn(|row| {
            let local = self.0.0[row];
            let xyz = [local[0], local[1], local[2]];
            std::array::from_fn(|axis| {
                (project(xyz, camera, row, axis)
                    + if axis == 3 { f64::from(local[3]) } else { 0.0 }) as f32
            })
        });
        let menu = Pose(world);
        finite_pose(menu).then_some(menu)
    }
}

fn project(local: [f32; 3], camera: Pose, row: usize, axis: usize) -> f64 {
    let anchor = if row == 3 {
        f64::from(camera.0[3][axis])
    } else {
        0.0
    };
    local
        .iter()
        .enumerate()
        .map(|(i, x)| f64::from(*x) * f64::from(camera.0[i][axis]))
        .sum::<f64>()
        + anchor
}

fn dot(xyz: [f32; 3], vector: [f32; 4]) -> f32 {
    xyz.iter().zip(vector).map(|(a, b)| a * b).sum()
}

fn finite_pose(pose: Pose) -> bool {
    pose.0.iter().flatten().all(|value| value.is_finite())
}

fn camera_basis(pose: Pose) -> bool {
    finite_pose(pose)
        && (0..3).all(|i| {
            (0..=i).all(|j| {
                let axis: [f32; 3] = pose.0[i][..3].try_into().unwrap();
                (dot(axis, pose.0[j]) - if i == j { 1.0 } else { 0.0 }).abs() <= 0.01
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: Pose = Pose([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [10.0, 20.0, 30.0, 1.0],
    ]);

    #[test]
    fn editor_anchor_uses_the_opening_view_until_the_next_open() {
        let mut view = EditorView::default();
        let mut moved = ENTRY;
        moved.0[3][0] += 6.0;
        assert!(!view.set_mode(false, Some(ENTRY)));
        assert_eq!(view.fixed(), None);
        assert!(!view.set_mode(true, Some(ENTRY)));
        assert!(!view.set_mode(true, Some(moved)));
        assert_eq!(view.fixed(), Some(ENTRY));
        assert!(view.set_mode(false, Some(moved)));
        assert_eq!(view.fixed(), None);
        assert!(!view.set_mode(true, Some(moved)));
        assert_eq!(view.fixed(), Some(moved));
    }

    #[test]
    fn editor_anchor_waits_for_the_first_valid_opening_view() {
        let mut view = EditorView::default();
        view.set_mode(true, Some(Pose([[0.0; 4]; 4])));
        assert_eq!(view.fixed(), None);
        view.set_mode(true, Some(ENTRY));
        assert_eq!(view.fixed(), Some(ENTRY));
    }

    #[test]
    fn a_moving_parent_does_not_move_the_fixed_menu_in_world_space() {
        let mut editor = EditorView::default();
        editor.set_mode(true, Some(ENTRY));
        let mut native_menu = ENTRY;
        native_menu.0[3] = [10.0, 19.0, 33.0, 1.0];
        let anchor = MenuAnchor::new(ENTRY, native_menu).unwrap();
        let parent = ENTRY;
        let mut moved_parent = parent;
        moved_parent.0[3][0] += 9.0;
        editor.set_mode(true, Some(moved_parent));
        let world = anchor.at(editor.fixed().unwrap()).unwrap();
        assert_eq!(world, native_menu);
        let local = local_pose(Some(parent), world, native_menu).unwrap();
        let moved_local = local_pose(Some(moved_parent), world, native_menu).unwrap();
        assert_eq!(local.0[3][0], 0.0);
        assert_eq!(moved_local.0[3][0], -9.0);
    }

    #[test]
    fn moving_the_camera_keeps_the_menu_at_its_initial_offset() {
        let mut menu = ENTRY;
        menu.0[3] = [10.0, 19.0, 33.0, 1.0];
        let relative = MenuAnchor::new(ENTRY, menu).unwrap();
        assert_eq!(relative.at(ENTRY), Some(menu));
        let mut moved = ENTRY;
        moved.0[3] = [20.0, 25.0, 35.0, 1.0];
        assert_eq!(relative.at(moved).unwrap().0[3], [20.0, 24.0, 38.0, 1.0]);
        assert_eq!(relative.at(ENTRY), Some(menu));
    }

    #[test]
    fn turning_the_camera_rotates_the_menu_and_its_offset() {
        let mut menu = ENTRY;
        menu.0[3] = [10.0, 19.0, 33.0, 1.0];
        let relative = MenuAnchor::new(ENTRY, menu).unwrap();
        let turned = Pose([
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, 0.0],
            [15.0, 20.0, 26.0, 1.0],
        ]);
        let menu = relative.at(turned).unwrap();
        assert_eq!(menu.0[..3], turned.0[..3]);
        assert_eq!(menu.0[3], [18.0, 19.0, 26.0, 1.0]);
    }

    #[test]
    fn refuses_invalid_game_matrices() {
        let invalid = Pose([[0.0; 4]; 4]);
        assert!(MenuAnchor::new(invalid, ENTRY).is_none());
        let mut non_finite = ENTRY;
        non_finite.0[3][0] = f32::NAN;
        assert!(MenuAnchor::new(ENTRY, non_finite).is_none());
        assert!(MenuAnchor::new(ENTRY, ENTRY).unwrap().at(invalid).is_none());
    }

    #[test]
    fn preserves_the_engines_fourth_lane_when_moving_a_scaled_panel() {
        let mut camera = ENTRY;
        camera.0[0][3] = 1.0;
        camera.0[1][3] = 1.0;
        camera.0[2][3] = 1.0;
        camera.0[3][3] = 61.0;
        let mut menu = camera;
        menu.0[0] = [0.5, 0.0, 0.0, 0.5];
        menu.0[3] = [10.0, 19.0, 33.0, 63.0];
        let follow = MenuAnchor::new(camera, menu).unwrap();
        let mut moved = camera;
        moved.0[3] = [20.0, 25.0, 35.0, 81.0];
        let next = follow.at(moved).unwrap();
        assert_eq!(next.0[0], menu.0[0]);
        assert_eq!(next.0[3], [20.0, 24.0, 38.0, 83.0]);
    }

    #[test]
    fn converts_a_placed_panel_to_local_space_of_its_scaled_parent() {
        let parent = Pose([
            [0.0, 0.0, -2.0, -2.0],
            [0.0, 2.0, 0.0, 2.0],
            [2.0, 0.0, 0.0, 2.0],
            [100.0, 200.0, 300.0, 601.0],
        ]);
        let local = Pose([
            [0.5, 0.0, 0.0, 0.5],
            [0.0, 0.5, 0.0, 0.5],
            [0.0, 0.0, 0.5, 0.5],
            [1.0, -2.0, 3.0, 3.0],
        ]);
        let target = Pose([
            [0.0, 0.0, -1.0, -1.0],
            [0.0, 1.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 1.0],
            [106.0, 196.0, 298.0, 601.0],
        ]);
        assert_eq!(local_pose(Some(parent), target, local), Some(local));
        assert!(local_pose(Some(Pose([[0.0; 4]; 4])), target, local).is_none());
    }
}
