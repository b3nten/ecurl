//! Shared gameplay commands and configuration. No rendering dependencies here.
use bevy::prelude::*;

pub const SHEET_WIDTH: f32 = 4.75;
pub const SHEET_LENGTH: f32 = 45.72;
pub const TEE_Z: f32 = 17.375;
pub const HOG_Z: f32 = TEE_Z - 6.401;
pub const BACK_Z: f32 = TEE_Z + 1.829;
pub const STONE_RADIUS: f32 = 0.145;
pub const STONE_HEIGHT: f32 = 0.14;
pub const RELEASE: Vec3 = Vec3::new(0.0, STONE_HEIGHT / 2.0 + 0.002, -20.8);
pub const ARROW_LENGTH: f32 = 12.0;
pub const MAX_SHOT_SPEED: f32 = 6.0;
pub const MAX_AIM_ANGLE: f32 = 10.0 * std::f32::consts::PI / 180.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoneColor {
    #[default]
    Red,
    Yellow,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Stone {
    pub id: u64,
    pub color: StoneColor,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoundaryMode {
    #[default]
    Remove,
    Bumpers,
}

#[derive(Resource, Clone, Debug)]
pub struct PhysicsTuning {
    pub drag: f32,
    pub curl: f32,
    pub restitution: f32,
    /// 0 disables sweeping; 1 gives its full effect.
    pub sweep_effect: f32,
}
impl Default for PhysicsTuning {
    fn default() -> Self {
        Self {
            drag: 0.30,
            curl: 0.09,
            restitution: 0.999,
            sweep_effect: 0.5,
        }
    }
}

#[derive(Resource, Default, Debug)]
pub struct Practice {
    pub in_flight: bool,
    /// A very short shot may obstruct the delivery position; undo or clear it.
    pub delivery_blocked: bool,
    pub shot_count: usize,
    pub sweep_allowed: bool,
    pub delivered_stone: Option<u64>,
}

#[derive(Resource, Default, Debug)]
pub struct SweepInput {
    pub held: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    House,
    Hack,
}

#[derive(Resource, Debug)]
pub struct AimState {
    pub broom: Vec3,
    pub view: ViewMode,
    pub yaw: f32,
    pub power: f32,
    pub dragging: bool,
    pub clockwise: bool,
    pub color: StoneColor,
    pub manual_camera: bool,
    pub tuning_open: bool,
}
impl Default for AimState {
    fn default() -> Self {
        Self {
            broom: Vec3::new(0.0, 0.01, TEE_Z),
            view: ViewMode::House,
            yaw: 0.0,
            power: 0.0,
            dragging: false,
            clockwise: true,
            color: StoneColor::Red,
            manual_camera: false,
            tuning_open: false,
        }
    }
}
impl AimState {
    pub fn direction(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }
    pub fn shot(&self) -> ShotCommand {
        ShotCommand {
            direction: self.direction(),
            // Reserve the gesture for the useful upper 40% of release speeds.
            // Zero remains zero so an untouched/cancelled pull cannot launch.
            speed: if self.power <= 0.0 {
                0.0
            } else {
                (0.6 + 0.4 * self.power.clamp(0.0, 1.0)) * MAX_SHOT_SPEED
            },
            spin: if self.clockwise { -0.8 } else { 0.8 },
            color: self.color,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ShotCommand {
    pub direction: Vec3,
    pub speed: f32,
    pub spin: f32,
    pub color: StoneColor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    #[default]
    Empty,
    Nose,
    Angle,
    Double,
}

#[derive(Message, Clone, Copy, Debug)]
pub enum GameCommand {
    Launch(ShotCommand),
    /// Place a stationary stone by hand. Only `position.x`/`position.z` matter;
    /// `position.y` is validated for finiteness and then replaced by `STONE_HEIGHT / 2.0`.
    PlaceStone {
        position: Vec3,
        color: StoneColor,
    },
    Undo,
    Clear,
    LoadPreset(Preset),
    SetBoundary(BoundaryMode),
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub enum GameSet {
    Input,
    Commands,
    Presentation,
}

pub struct GameModelPlugin;
impl Plugin for GameModelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AimState>()
            .init_resource::<Practice>()
            .init_resource::<SweepInput>()
            .init_resource::<PhysicsTuning>()
            .init_resource::<BoundaryMode>()
            .add_message::<GameCommand>()
            .configure_sets(
                Update,
                (GameSet::Input, GameSet::Commands, GameSet::Presentation).chain(),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pull_spans_only_the_upper_forty_percent_of_shot_speed() {
        let mut aim = AimState::default();
        for (power, fraction) in [
            (0.0, 0.0),
            (0.001, 0.6004),
            (0.5, 0.8),
            (1.0, 1.0),
            (2.0, 1.0),
        ] {
            aim.power = power;
            assert!((aim.shot().speed - fraction * MAX_SHOT_SPEED).abs() < 1e-5);
        }
    }
}
