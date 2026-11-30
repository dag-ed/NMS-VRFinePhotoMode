use std::io;

use crate::{
    optics::{DOF_VARIABLE, FLARE_VARIABLE},
    settings::Size,
};

pub const PHOTO_STAGE: &str = "PhotoCleanCapture";
const UI_STAGES: [&str; 3] = ["UI", "NonSimulationUIClear", "NonSimulationUI"];
const WEATHER_AND_WATER: [&str; 9] = [
    "WaterRenderer",
    "WaterState",
    "WaterReflections",
    "WaterGodRaysEnabled",
    "RefractionsEnabled",
    "LightShaftsEnabled",
    "LightShaftsBlurEnabled",
    "FogQuality",
    "CloudQuality",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Stage {
    pub pipeline: u32,
    pub index: i32,
}

pub trait Scene {
    fn stage_count(&self, pipeline: u32) -> i32;
    fn stage_index(&self, pipeline: u32, name: &str) -> Option<i32>;
    fn stage_enabled(&self, stage: Stage) -> i32;
    fn set_stage_enabled(&mut self, stage: Stage, value: i32);
    fn variable_index(&self, pipeline: u32, name: &str) -> Option<i32>;
    fn variable(&self, pipeline: u32, index: i32) -> i32;
    fn set_variable(&mut self, pipeline: u32, index: i32, value: i32);
}

pub fn copy_capture_state(
    scene: &mut impl Scene,
    source: u32,
    destination: u32,
    photo: bool,
) -> io::Result<()> {
    let count = scene.stage_count(source);
    if count < 0 || count.checked_add(1) != Some(scene.stage_count(destination)) {
        return Err(io::Error::other("Unexpected sized scene layout"));
    }
    if photo {
        let mut variables = [(0, 0); WEATHER_AND_WATER.len()];
        for (slot, name) in variables.iter_mut().zip(WEATHER_AND_WATER) {
            let a = scene.variable_index(source, name);
            let b = scene.variable_index(destination, name);
            match (a, b) {
                (Some(a), Some(b)) if a >= 0 && b >= 0 => *slot = (a, b),
                _ => return Err(io::Error::other(format!("Missing photo variable {name}"))),
            }
        }
        for ((a, b), name) in variables.into_iter().zip(WEATHER_AND_WATER) {
            let value = scene.variable(source, a);
            if value != scene.variable(destination, b) {
                scene.set_variable(destination, b, value);
                if value != scene.variable(destination, b) {
                    return Err(io::Error::other(format!(
                        "Photo variable {name} did not take effect"
                    )));
                }
            }
        }
    }
    for index in 0..count {
        let value = scene.stage_enabled(Stage {
            pipeline: source,
            index,
        });
        let target = Stage {
            pipeline: destination,
            index,
        };
        if value != scene.stage_enabled(target) {
            scene.set_stage_enabled(target, value);
        }
    }
    Ok(())
}

#[derive(Default)]
pub struct PhotoStage {
    active: Option<Stage>,
    retry: bool,
}

impl PhotoStage {
    pub fn is_pending(&self) -> bool {
        self.active.is_some()
    }

    pub fn activate(
        &mut self,
        scene: &mut impl Scene,
        source: u32,
        target: Stage,
        focus: i32,
        lens_flare: bool,
    ) -> io::Result<()> {
        let stage_count = scene.stage_count(target.pipeline);
        if self.is_pending()
            || source == target.pipeline
            || target.index < 0
            || target.index >= stage_count
            || scene.stage_index(target.pipeline, PHOTO_STAGE) != Some(target.index)
            || scene.stage_enabled(target) != 0
        {
            return Err(io::Error::other("Cannot activate the selected photo stage"));
        }
        let mut ui = [target; UI_STAGES.len()];
        for (stage, name) in ui.iter_mut().zip(UI_STAGES) {
            stage.index = scene
                .stage_index(target.pipeline, name)
                .filter(|index| (0..stage_count).contains(index))
                .ok_or_else(|| io::Error::other(format!("Missing private photo stage {name}")))?;
        }
        let lens = [
            (DOF_VARIABLE, focus),
            (FLARE_VARIABLE, i32::from(lens_flare)),
        ];
        let mut indices = [0; 2];
        for (index, (name, _)) in indices.iter_mut().zip(lens) {
            *index = scene
                .variable_index(target.pipeline, name)
                .filter(|index| *index >= 0)
                .ok_or_else(|| io::Error::other(format!("Missing photo variable {name}")))?;
        }
        copy_capture_state(scene, source, target.pipeline, true)?;
        // Leaving Photo Mode can make the live menu visible before the queued draw.
        for stage in ui {
            if scene.stage_enabled(stage) != 0 {
                scene.set_stage_enabled(stage, 0);
                if scene.stage_enabled(stage) != 0 {
                    return Err(io::Error::other("Private photo UI stage is still enabled"));
                }
            }
        }
        for (index, (_, value)) in indices.into_iter().zip(lens) {
            if scene.variable(target.pipeline, index) != value {
                scene.set_variable(target.pipeline, index, value);
            }
        }
        for (index, (name, value)) in indices.into_iter().zip(lens) {
            if scene.variable(target.pipeline, index) != value {
                return Err(io::Error::other(format!(
                    "Photo variable {name} did not take effect"
                )));
            }
        }
        self.active = Some(target);
        scene.set_stage_enabled(target, 1);
        if scene.stage_enabled(target) != 1 {
            let restore = self.restore(scene);
            return Err(restore
                .err()
                .unwrap_or_else(|| io::Error::other("Photo stage activation unconfirmed")));
        }
        Ok(())
    }

    pub fn restore(&mut self, scene: &mut impl Scene) -> io::Result<()> {
        let Some(stage) = self.active else {
            return Ok(());
        };
        if self.retry && scene.stage_index(stage.pipeline, PHOTO_STAGE) != Some(stage.index) {
            return Err(io::Error::other(
                "Cannot retry restoration: original photo stage unavailable",
            ));
        }
        scene.set_stage_enabled(stage, 0);
        if scene.stage_enabled(stage) != 0 {
            self.retry = true;
            return Err(io::Error::other("Photo stage restoration unconfirmed"));
        }
        self.active = None;
        self.retry = false;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projection {
    pub vertical_fov: f32,
    pub aspect: f32,
}

pub fn base_projection(
    game_fov: f32,
    third_person: bool,
    camera_mode: u32,
    desktop_first: f32,
    desktop_third: f32,
) -> Option<Projection> {
    let vertical_fov = match (camera_mode, third_person) {
        (5, false) => desktop_third * 0.5,
        (4, true) => desktop_first * 0.5,
        _ => game_fov,
    };
    (vertical_fov.is_finite() && vertical_fov > 0.0 && vertical_fov < 180.0).then_some(Projection {
        vertical_fov,
        aspect: Size::BASE_THUMBNAIL.aspect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct TestScene {
        source_vars: [i32; 9],
        destination_vars: [i32; 9],
        lens: [i32; 2],
        stages: [i32; 5],
        missing_var: Option<&'static str>,
        rejected_var: Option<&'static str>,
        fail_stage_write: bool,
    }
    impl Scene for TestScene {
        fn stage_count(&self, pipeline: u32) -> i32 {
            if pipeline == 1 { 4 } else { 5 }
        }
        fn stage_index(&self, pipeline: u32, name: &str) -> Option<i32> {
            match (pipeline, name) {
                (2, PHOTO_STAGE) => Some(4),
                (1 | 2, name) => UI_STAGES
                    .iter()
                    .position(|stage| *stage == name)
                    .map(|i| i as i32 + 1),
                _ => None,
            }
        }
        fn stage_enabled(&self, stage: Stage) -> i32 {
            if stage.pipeline == 1 {
                1
            } else {
                self.stages[stage.index as usize]
            }
        }
        fn set_stage_enabled(&mut self, stage: Stage, value: i32) {
            if stage.index != 4 || !self.fail_stage_write {
                self.stages[stage.index as usize] = value;
            }
        }
        fn variable_index(&self, pipeline: u32, name: &str) -> Option<i32> {
            if pipeline == 2 && self.missing_var == Some(name) {
                return None;
            }
            if pipeline == 2 {
                match name {
                    DOF_VARIABLE => return Some(9),
                    FLARE_VARIABLE => return Some(10),
                    _ => (),
                }
            }
            WEATHER_AND_WATER
                .iter()
                .position(|variable| *variable == name)
                .map(|n| n as i32)
        }
        fn variable(&self, pipeline: u32, index: i32) -> i32 {
            if pipeline == 1 {
                self.source_vars[index as usize]
            } else if index >= 9 {
                self.lens[(index - 9) as usize]
            } else {
                self.destination_vars[index as usize]
            }
        }
        fn set_variable(&mut self, _: u32, index: i32, value: i32) {
            match index {
                9 if self.rejected_var != Some(DOF_VARIABLE) => self.lens[0] = value,
                10 if self.rejected_var != Some(FLARE_VARIABLE) => self.lens[1] = value,
                9 | 10 => (),
                _ => self.destination_vars[index as usize] = value,
            }
        }
    }

    #[test]
    fn copies_current_effects_and_restores_the_private_stage() {
        let mut scene = TestScene {
            source_vars: [1, 3, 1, 0, 1, 1, 1, 3, 2],
            ..Default::default()
        };
        let mut activation = PhotoStage::default();
        let target = Stage {
            pipeline: 2,
            index: 4,
        };
        activation
            .activate(&mut scene, 1, target, 0, false)
            .unwrap();
        assert_eq!(scene.destination_vars, scene.source_vars);
        for index in 1..=3 {
            assert_eq!(scene.stage_enabled(Stage { pipeline: 1, index }), 1);
            assert_eq!(scene.stage_enabled(Stage { pipeline: 2, index }), 0);
        }
        assert!(activation.is_pending());
        assert!(
            activation
                .activate(&mut scene, 1, target, 0, false)
                .is_err()
        );
        scene.fail_stage_write = true;
        assert!(activation.restore(&mut scene).is_err());
        assert!(activation.is_pending());
        scene.fail_stage_write = false;
        activation.restore(&mut scene).unwrap();
        assert!(!activation.is_pending());
        assert_eq!(scene.stage_enabled(target), 0);
        scene.source_vars = [0; 9];
        activation
            .activate(&mut scene, 1, target, 0, false)
            .unwrap();
        assert_eq!(scene.destination_vars, [0; 9]);
        activation.restore(&mut scene).unwrap();
    }

    #[test]
    fn missing_effect_fails_before_changing_private_pipeline() {
        let mut scene = TestScene {
            source_vars: [1; 9],
            missing_var: Some("CloudQuality"),
            ..Default::default()
        };
        let mut activation = PhotoStage::default();
        assert!(
            activation
                .activate(
                    &mut scene,
                    1,
                    Stage {
                        pipeline: 2,
                        index: 4
                    },
                    0,
                    false,
                )
                .is_err()
        );
        assert!(!activation.is_pending());
        assert_eq!(scene.destination_vars, [0; 9]);
        assert_eq!(scene.stages, [0; 5]);
    }

    #[test]
    fn a_shot_requires_both_lens_parameters_to_match_after_the_previous_shot() {
        let target = Stage {
            pipeline: 2,
            index: 4,
        };
        let mut scene = TestScene::default();
        let mut activation = PhotoStage::default();
        activation
            .activate(&mut scene, 1, target, 14, true)
            .unwrap();
        assert_eq!(scene.lens, [14, 1]);
        activation.restore(&mut scene).unwrap();

        for key in [DOF_VARIABLE, FLARE_VARIABLE] {
            scene.missing_var = Some(key);
            assert!(
                activation
                    .activate(&mut scene, 1, target, 22, false)
                    .is_err()
            );
            assert!(!activation.is_pending());
            assert_eq!(scene.stage_enabled(target), 0);
        }
        scene.missing_var = None;

        for key in [DOF_VARIABLE, FLARE_VARIABLE] {
            scene.lens = [14, 1];
            scene.rejected_var = Some(key);
            assert!(
                activation
                    .activate(&mut scene, 1, target, 22, false)
                    .is_err()
            );
            assert!(!activation.is_pending());
            assert_eq!(scene.stage_enabled(target), 0);
        }
        scene.rejected_var = None;
        activation
            .activate(&mut scene, 1, target, 22, false)
            .unwrap();
        assert_eq!(scene.lens, [22, 0]);
        activation.restore(&mut scene).unwrap();
    }

    #[test]
    fn only_on_foot_alternatives_use_desktop_fov() {
        for (camera, third_person, expected) in [
            (4, false, 37.5),
            (4, true, 35.0),
            (5, false, 47.5),
            (6, true, 37.5),
            (7, false, 37.5),
            (15, false, 37.5),
        ] {
            let result = base_projection(37.5, third_person, camera, 70.0, 95.0).unwrap();
            assert_eq!(
                result,
                Projection {
                    vertical_fov: expected,
                    aspect: 16.0 / 9.0
                }
            );
        }
    }
}
