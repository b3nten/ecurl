//! Headless-capable 3D curling simulation. Ice behavior is applied only at supporting contacts.
// Bevy systems expose their independent resources and component access in their signatures.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use avian3d::{
    collision::collider::contact_query::contact, dynamics::solver::SolverConfig, prelude::*,
};
use bevy::{ecs::message::MessageCursor, prelude::*};
use std::collections::HashMap;

use crate::model::*;

/// Marks physical sheet geometry that has a separate visual representation.
#[derive(Component)]
pub struct ColliderOnly;

/// Contact-dependent surface behavior; future ramps can use the same component.
#[derive(Component, Clone, Copy, Debug)]
pub struct IceSurface {
    pub drag_scale: f32,
    pub curl_scale: f32,
}

impl Default for IceSurface {
    fn default() -> Self {
        Self {
            drag_scale: 1.0,
            curl_scale: 1.0,
        }
    }
}

#[derive(Component)]
struct Bumper;

#[derive(Resource, Default)]
struct StoneIds(u64);

#[derive(Clone)]
struct StoneSnapshot {
    stone: Stone,
    position: Vec3,
    rotation: Quat,
    velocity: Vec3,
    angular_velocity: Vec3,
    sleeping: bool,
}

#[derive(Clone)]
struct ShotSnapshot {
    stones: Vec<StoneSnapshot>,
    shot_count: usize,
    delivered_stone: Option<u64>,
}

#[derive(Resource, Default)]
struct ShotHistory(Vec<ShotSnapshot>);

pub struct CurlingPhysicsPlugin;

impl Plugin for CurlingPhysicsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(
            PhysicsPlugins::default().set(PhysicsInterpolationPlugin::interpolate_all()),
        )
        .insert_resource(Time::<Fixed>::from_hz(120.0))
        .insert_resource(SubstepCount(2))
        .insert_resource(TimeToSleep(0.25))
        .insert_resource(SolverConfig {
            restitution_threshold: 0.05,
            restitution_iterations: 8,
            ..default()
        })
        .init_resource::<StoneIds>()
        .init_resource::<ShotHistory>()
        .add_systems(Startup, create_sheet)
        .add_systems(
            Update,
            (handle_commands, update_contact_tuning)
                .chain()
                .in_set(GameSet::Commands),
        )
        .add_systems(
            PhysicsSchedule,
            ice_behavior
                .after(PhysicsStepSystems::NarrowPhase)
                .before(PhysicsStepSystems::Solver),
        )
        .add_systems(
            FixedPostUpdate,
            (remove_out_of_bounds, update_practice)
                .chain()
                .after(PhysicsSystems::Writeback),
        );
    }
}

fn create_sheet(mut commands: Commands) {
    commands.spawn((
        Name::new("Ice collider"),
        ColliderOnly,
        IceSurface::default(),
        RigidBody::Static,
        Collider::cuboid(SHEET_WIDTH, 0.2, SHEET_LENGTH),
        Transform::from_xyz(0.0, -0.1, 0.0),
        Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
        Restitution::ZERO.with_combine_rule(CoefficientCombine::Min),
    ));
}

fn spawn_stone(world: &mut World, state: &StoneSnapshot) -> Entity {
    let restitution = world
        .resource::<PhysicsTuning>()
        .restitution
        .clamp(0.0, 1.0);
    // Explicit inertia keeps mass and inertia consistent regardless of collider density.
    let side_inertia = 20.0 * (3.0 * STONE_RADIUS.powi(2) + STONE_HEIGHT.powi(2)) / 12.0;
    let yaw_inertia = 10.0 * STONE_RADIUS.powi(2);
    let mut entity = world.spawn((
        Name::new(format!("Stone {}", state.stone.id)),
        state.stone,
        RigidBody::Dynamic,
        Collider::cylinder(STONE_RADIUS, STONE_HEIGHT),
        Mass(20.0),
        AngularInertia::new(Vec3::new(side_inertia, yaw_inertia, side_inertia)),
        Transform::from_translation(state.position).with_rotation(state.rotation),
        Position(state.position),
        Rotation(state.rotation),
        LinearVelocity(state.velocity),
        AngularVelocity(state.angular_velocity),
        Friction::new(0.005).with_combine_rule(CoefficientCombine::Min),
        Restitution::new(restitution).with_combine_rule(CoefficientCombine::Min),
        // Keep this above one maximum-speed timestep: Avian also uses this bound
        // when calculating impact speed for restitution. CCD remains a safety net.
        SpeculativeMargin(0.1),
        SweptCcd::default(),
    ));
    entity.insert(SleepThreshold {
        linear: 0.015,
        angular: 0.05,
    });
    if state.sleeping {
        entity.insert(Sleeping);
    }
    entity.id()
}

fn next_stone(world: &mut World, color: StoneColor, position: Vec3) -> StoneSnapshot {
    let mut ids = world.resource_mut::<StoneIds>();
    ids.0 += 1;
    StoneSnapshot {
        stone: Stone { id: ids.0, color },
        position,
        rotation: Quat::IDENTITY,
        velocity: Vec3::ZERO,
        angular_velocity: Vec3::ZERO,
        sleeping: false,
    }
}

fn snapshot(world: &mut World) -> ShotSnapshot {
    let mut query = world.query::<(
        &Stone,
        &Position,
        &Rotation,
        &LinearVelocity,
        &AngularVelocity,
        Has<Sleeping>,
    )>();
    let stones = query
        .iter(world)
        .map(
            |(stone, pos, rot, velocity, spin, sleeping)| StoneSnapshot {
                stone: *stone,
                position: pos.0,
                rotation: rot.0,
                velocity: velocity.0,
                angular_velocity: spin.0,
                sleeping,
            },
        )
        .collect();
    let practice = world.resource::<Practice>();
    ShotSnapshot {
        stones,
        shot_count: practice.shot_count,
        delivered_stone: practice.delivered_stone,
    }
}

fn despawn_stones(world: &mut World) {
    let mut query = world.query_filtered::<Entity, With<Stone>>();
    let entities: Vec<_> = query.iter(world).collect();
    for entity in entities {
        world.despawn(entity);
    }
}

/// Overlap test between a stone centred at `candidate` and an existing collider.
/// Touching stones only graze, so a negligible penetration still counts as free.
fn stone_penetrates(collider: &Collider, position: Vec3, rotation: Quat, candidate: Vec3) -> bool {
    contact(
        &Collider::cylinder(STONE_RADIUS, STONE_HEIGHT),
        candidate,
        Quat::IDENTITY,
        collider,
        position,
        rotation,
        0.0,
    )
    .is_ok_and(|contact| contact.is_some_and(|contact| contact.penetration > 0.0001))
}

fn obstructs_delivery(collider: &Collider, position: Vec3, rotation: Quat) -> bool {
    stone_penetrates(collider, position, rotation, RELEASE)
}

/// Manual placement keeps the whole rock on the ice.
fn inside_sheet(position: Vec3, mode: BoundaryMode) -> bool {
    let half_width = SHEET_WIDTH / 2.0 - STONE_RADIUS;
    let half_length = SHEET_LENGTH / 2.0 - STONE_RADIUS;
    let on_sheet =
        position.x.abs() <= half_width && position.z >= -half_length && position.z <= half_length;
    // Remove mode despawns any stone reaching past BACK_Z, so a placed rock
    // must stay fully inside it to survive the next fixed step.
    let before_back = mode != BoundaryMode::Remove || position.z <= BACK_Z - STONE_RADIUS;
    on_sheet && before_back
}

fn placement_overlaps(world: &mut World, position: Vec3) -> bool {
    let mut query = world.query_filtered::<(&Collider, &Position, &Rotation), With<Stone>>();
    query
        .iter(world)
        .any(|(collider, stone_position, rotation)| {
            stone_penetrates(collider, stone_position.0, rotation.0, position)
        })
}

fn delivery_blocked(world: &mut World) -> bool {
    let mut query = world.query_filtered::<(&Collider, &Position, &Rotation), With<Stone>>();
    query
        .iter(world)
        .any(|(collider, position, rotation)| obstructs_delivery(collider, position.0, rotation.0))
}

fn handle_commands(world: &mut World, mut cursor: Local<MessageCursor<GameCommand>>) {
    let requests: Vec<_> = cursor
        .read(world.resource::<Messages<GameCommand>>())
        .copied()
        .collect();
    for request in requests {
        match request {
            GameCommand::Launch(shot) => {
                if world.resource::<Practice>().in_flight
                    || !shot.speed.is_finite()
                    || !shot.spin.is_finite()
                    || !shot.direction.is_finite()
                {
                    continue;
                }
                let direction =
                    Vec3::new(shot.direction.x, 0.0, shot.direction.z).normalize_or_zero();
                if direction == Vec3::ZERO || shot.speed <= 0.0 {
                    continue;
                }
                // A tiny shot may stop at the hack. Never create an overlapping
                // dynamic body there; the player can recover with Undo or Clear.
                if delivery_blocked(world) {
                    world.resource_mut::<Practice>().delivery_blocked = true;
                    continue;
                }
                let before = snapshot(world);
                world.resource_mut::<ShotHistory>().0.push(before);
                let mut stone = next_stone(world, shot.color, RELEASE);
                stone.velocity = direction * shot.speed.clamp(0.0, MAX_SHOT_SPEED);
                stone.angular_velocity = Vec3::Y * shot.spin.clamp(-4.0, 4.0);
                spawn_stone(world, &stone);
                let mut practice = world.resource_mut::<Practice>();
                practice.in_flight = true;
                practice.delivery_blocked = true;
                practice.shot_count += 1;
                practice.delivered_stone = Some(stone.stone.id);
                practice.sweep_allowed = true;
                world.resource_mut::<SweepInput>().held = false;
            }
            GameCommand::PlaceStone { position, color } => {
                if world.resource::<Practice>().in_flight || !position.is_finite() {
                    continue;
                }
                let spot = Vec3::new(position.x, STONE_HEIGHT / 2.0, position.z);
                let mode = *world.resource::<BoundaryMode>();
                if !inside_sheet(spot, mode) || placement_overlaps(world, spot) {
                    continue;
                }
                let before = snapshot(world);
                world.resource_mut::<ShotHistory>().0.push(before);
                let mut stone = next_stone(world, color, spot);
                // Start resting directly on the ice, without the delivery's drop.
                // Sleeping bodies still wake normally when hit by another stone.
                stone.sleeping = true;
                spawn_stone(world, &stone);
                world.resource_mut::<Practice>().delivery_blocked = delivery_blocked(world);
            }
            GameCommand::Undo => {
                let previous = world.resource_mut::<ShotHistory>().0.pop();
                if let Some(previous) = previous {
                    despawn_stones(world);
                    for stone in &previous.stones {
                        spawn_stone(world, stone);
                    }
                    let delivery_blocked = delivery_blocked(world);
                    *world.resource_mut::<Practice>() = Practice {
                        in_flight: false,
                        delivery_blocked,
                        shot_count: previous.shot_count,
                        delivered_stone: previous.delivered_stone,
                        sweep_allowed: false,
                    };
                    world.resource_mut::<SweepInput>().held = false;
                }
            }
            GameCommand::Clear | GameCommand::LoadPreset(_) => {
                despawn_stones(world);
                world.resource_mut::<ShotHistory>().0.clear();
                *world.resource_mut::<Practice>() = Practice::default();
                world.resource_mut::<SweepInput>().held = false;
                let preset = match request {
                    GameCommand::LoadPreset(preset) => preset,
                    _ => Preset::Empty,
                };
                let positions: &[Vec3] = match preset {
                    Preset::Empty => &[],
                    Preset::Nose => &[Vec3::new(0.0, RELEASE.y, TEE_Z)],
                    Preset::Angle => &[Vec3::new(0.2, RELEASE.y, TEE_Z)],
                    Preset::Double => &[
                        Vec3::new(-0.1, RELEASE.y, TEE_Z - 0.65),
                        Vec3::new(0.18, RELEASE.y, TEE_Z + 0.2),
                    ],
                };
                for (index, position) in positions.iter().enumerate() {
                    let color = if index % 2 == 0 {
                        StoneColor::Yellow
                    } else {
                        StoneColor::Red
                    };
                    let state = next_stone(world, color, *position);
                    spawn_stone(world, &state);
                }
                let blocked = delivery_blocked(world);
                world.resource_mut::<Practice>().delivery_blocked = blocked;
            }
            GameCommand::SetBoundary(mode) => {
                if world.resource::<Practice>().in_flight {
                    continue;
                }
                *world.resource_mut::<BoundaryMode>() = mode;
                let mut query = world.query_filtered::<Entity, With<Bumper>>();
                let old: Vec<_> = query.iter(world).collect();
                for entity in old {
                    world.despawn(entity);
                }
                if mode == BoundaryMode::Bumpers {
                    let half_width = SHEET_WIDTH / 2.0;
                    let half_length = SHEET_LENGTH / 2.0;
                    for (position, size) in [
                        (
                            Vec3::new(-half_width - 0.1, 0.2, 0.0),
                            Vec3::new(0.2, 0.5, SHEET_LENGTH + 0.4),
                        ),
                        (
                            Vec3::new(half_width + 0.1, 0.2, 0.0),
                            Vec3::new(0.2, 0.5, SHEET_LENGTH + 0.4),
                        ),
                        (
                            Vec3::new(0.0, 0.2, -half_length - 0.1),
                            Vec3::new(SHEET_WIDTH, 0.5, 0.2),
                        ),
                        (
                            Vec3::new(0.0, 0.2, half_length + 0.1),
                            Vec3::new(SHEET_WIDTH, 0.5, 0.2),
                        ),
                    ] {
                        world.spawn((
                            Name::new("Bumper collider"),
                            Bumper,
                            ColliderOnly,
                            RigidBody::Static,
                            Collider::cuboid(size.x, size.y, size.z),
                            Transform::from_translation(position),
                            Friction::new(0.01),
                            Restitution::new(0.8).with_combine_rule(CoefficientCombine::Min),
                        ));
                    }
                }
            }
        }
    }
}

fn update_contact_tuning(
    tuning: Res<PhysicsTuning>,
    practice: Res<Practice>,
    mut stones: Query<&mut Restitution, With<Stone>>,
) {
    if practice.in_flight {
        return;
    }
    let coefficient = tuning.restitution.clamp(0.0, 1.0);
    for mut restitution in &mut stones {
        if restitution.coefficient != coefficient {
            restitution.coefficient = coefficient;
        }
    }
}

/// Rotate tangent velocity without injecting kinetic energy, then dissipate contact drag.
fn slide_on_surface(
    velocity: &mut Vec3,
    angular_velocity: &mut Vec3,
    normal: Vec3,
    surface: IceSurface,
    tuning: &PhysicsTuning,
    sweep: bool,
    dt: f32,
) {
    let normal_velocity = normal * velocity.dot(normal);
    let tangent = *velocity - normal_velocity;
    let speed = tangent.length();
    let signed_spin = angular_velocity.dot(normal);
    let sweep_strength = if sweep {
        tuning.sweep_effect.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let drag = tuning.drag.max(0.0) * surface.drag_scale.max(0.0) * (1.0 - 0.45 * sweep_strength);
    let remaining_speed = (speed - drag * dt).max(0.0);
    if remaining_speed < 0.012 {
        *velocity = normal_velocity;
        *angular_velocity -= normal * signed_spin;
        return;
    }
    // The turn grows more apparent at low speed but fades smoothly close to rest.
    let slow_factor = (1.0 - speed.min(6.0) / 6.0).powi(2);
    let angular_turn = tuning.curl.max(0.0) * surface.curl_scale.max(0.0) * slow_factor
        / (speed + 0.3)
        * (signed_spin / 0.8).clamp(-1.0, 1.0)
        * (1.0 - 0.8 * sweep_strength)
        * dt;
    let direction = Quat::from_axis_angle(normal, angular_turn) * (tangent / speed);
    *velocity = direction * remaining_speed + normal_velocity;
    let remaining_spin = (signed_spin.abs() - 0.018 * dt).max(0.0) * signed_spin.signum();
    *angular_velocity += normal * (remaining_spin - signed_spin);
}

fn ice_behavior(
    collisions: Collisions,
    surfaces: Query<&IceSurface>,
    stone_entities: Query<&Stone>,
    mut stones: Query<
        (Entity, &Stone, &mut LinearVelocity, &mut AngularVelocity),
        Without<Sleeping>,
    >,
    tuning: Res<PhysicsTuning>,
    mut sweep_input: ResMut<SweepInput>,
    mut practice: ResMut<Practice>,
    time: Res<Time<Physics>>,
) {
    let mut supporting: HashMap<Entity, (Vec3, IceSurface)> = HashMap::new();
    for pair in collisions.iter() {
        let first_stone = stone_entities.get(pair.collider1).ok();
        let second_stone = stone_entities.get(pair.collider2).ok();
        if let (Some(first), Some(second)) = (first_stone, second_stone)
            && (practice.delivered_stone == Some(first.id)
                || practice.delivered_stone == Some(second.id))
        {
            practice.sweep_allowed = false;
            sweep_input.held = false;
        }
        for (stone, surface_entity, normal_sign) in [
            (pair.collider1, pair.collider2, -1.0),
            (pair.collider2, pair.collider1, 1.0),
        ] {
            if !stone_entities.contains(stone) {
                continue;
            }
            let Ok(surface) = surfaces.get(surface_entity) else {
                continue;
            };
            for manifold in &pair.manifolds {
                let normal = manifold.normal * normal_sign;
                if normal.y > 0.25
                    && manifold
                        .points
                        .iter()
                        .any(|point| point.penetration >= -0.001)
                {
                    supporting
                        .entry(stone)
                        .and_modify(|(sum, _)| *sum += normal)
                        .or_insert((normal, *surface));
                }
            }
        }
    }
    for (entity, stone, mut velocity, mut spin) in &mut stones {
        let Some((normal, surface)) = supporting.get(&entity) else {
            continue;
        };
        let sweep = sweep_input.held
            && practice.sweep_allowed
            && practice.delivered_stone == Some(stone.id);
        slide_on_surface(
            &mut velocity.0,
            &mut spin.0,
            normal.normalize(),
            *surface,
            &tuning,
            sweep,
            time.delta_secs(),
        );
    }
}

fn remove_out_of_bounds(
    mut commands: Commands,
    mode: Res<BoundaryMode>,
    mut practice: ResMut<Practice>,
    mut sweep: ResMut<SweepInput>,
    stones: Query<(Entity, &Stone, &Position, &ColliderAabb)>,
) {
    for (entity, stone, position, aabb) in &stones {
        let out = *mode == BoundaryMode::Remove
            && (aabb.min.x > SHEET_WIDTH / 2.0
                || aabb.max.x < -SHEET_WIDTH / 2.0
                || aabb.min.z > BACK_Z);
        if out || position.y < -5.0 {
            if practice.delivered_stone == Some(stone.id) {
                practice.sweep_allowed = false;
                sweep.held = false;
            }
            commands.entity(entity).despawn();
        }
    }
}

fn update_practice(
    mut practice: ResMut<Practice>,
    stones: Query<
        (
            &LinearVelocity,
            &AngularVelocity,
            Has<Sleeping>,
            &Collider,
            &Position,
            &Rotation,
        ),
        With<Stone>,
    >,
) {
    practice.in_flight = stones.iter().any(|(velocity, spin, sleeping, _, _, _)| {
        !sleeping
            && (velocity.length_squared() > 0.015_f32.powi(2)
                || spin.length_squared() > 0.05_f32.powi(2))
    });
    practice.delivery_blocked = stones
        .iter()
        .any(|(_, _, _, collider, position, rotation)| {
            obstructs_delivery(collider, position.0, rotation.0)
        });
    if !practice.in_flight {
        practice.sweep_allowed = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn simulation() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            GameModelPlugin,
            CurlingPhysicsPlugin,
        ));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / 120.0,
        )));
        app.finish();
        app.cleanup();
        app.update();
        app
    }

    fn step(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 120.0).ceil() as usize {
            app.update();
        }
    }

    fn request(app: &mut App, command: GameCommand) {
        app.world_mut()
            .resource_mut::<Messages<GameCommand>>()
            .write(command);
        app.update();
    }

    fn stone_at(app: &mut App, position: Vec3, velocity: Vec3) -> (Entity, u64) {
        let mut stone = next_stone(app.world_mut(), StoneColor::Yellow, position);
        stone.velocity = velocity;
        let entity = spawn_stone(app.world_mut(), &stone);
        (entity, stone.stone.id)
    }

    fn stone_count(app: &mut App) -> usize {
        app.world_mut().query::<&Stone>().iter(app.world()).count()
    }

    fn history_len(app: &App) -> usize {
        app.world().resource::<ShotHistory>().0.len()
    }

    fn placed_stones(app: &mut App) -> Vec<(Stone, Vec3)> {
        let mut query = app.world_mut().query::<(&Stone, &Position)>();
        let mut stones: Vec<_> = query
            .iter(app.world())
            .map(|(stone, position)| (*stone, position.0))
            .collect();
        stones.sort_by_key(|(stone, _)| stone.id);
        stones
    }

    fn on_ice(x: f32, z: f32) -> Vec3 {
        Vec3::new(x, RELEASE.y, z)
    }

    fn place(app: &mut App, position: Vec3, color: StoneColor) {
        request(app, GameCommand::PlaceStone { position, color });
    }

    fn launch(app: &mut App, speed: f32, spin: f32) -> Entity {
        request(
            app,
            GameCommand::Launch(ShotCommand {
                direction: Vec3::Z,
                speed,
                spin,
                color: StoneColor::Red,
            }),
        );
        let id = app.world().resource::<Practice>().delivered_stone.unwrap();
        let mut query = app.world_mut().query::<(Entity, &Stone)>();
        query
            .iter(app.world())
            .find(|(_, stone)| stone.id == id)
            .unwrap()
            .0
    }

    #[test]
    fn nose_hit_transfers_momentum_and_does_not_tunnel_at_max_power() {
        for speed in [3.0, MAX_SHOT_SPEED] {
            let mut app = simulation();
            app.world_mut().resource_mut::<PhysicsTuning>().curl = 0.0;
            let (target, _) = stone_at(&mut app, Vec3::new(0.0, RELEASE.y, -19.8), Vec3::ZERO);
            step(&mut app, 0.1);
            let shooter = launch(&mut app, speed, 0.0);
            step(&mut app, 0.4);
            let shooter_speed = app.world().get::<LinearVelocity>(shooter).unwrap().z;
            let target_speed = app.world().get::<LinearVelocity>(target).unwrap().z;
            assert!(
                shooter_speed.abs() <= speed * 0.05,
                "shooter {shooter_speed}, target {target_speed}, input {speed}"
            );
            assert!(
                target_speed > speed * 0.9,
                "target {target_speed}, input {speed}"
            );
        }
    }

    #[test]
    fn default_drag_shortens_post_hit_runout_without_changing_bounce() {
        let mut distances = Vec::new();
        for drag in [0.12, PhysicsTuning::default().drag] {
            let mut app = simulation();
            let tuning = &mut *app.world_mut().resource_mut::<PhysicsTuning>();
            tuning.drag = drag;
            tuning.curl = 0.0;
            let start = on_ice(0.0, -19.8);
            let (target, _) = stone_at(&mut app, start, Vec3::ZERO);
            step(&mut app, 0.1);
            launch(&mut app, 2.0, 0.0);
            step(&mut app, 18.0);
            let position = app.world().get::<Position>(target).unwrap().0;
            let velocity = app.world().get::<LinearVelocity>(target).unwrap().0;
            assert!(
                velocity.length() < 0.02,
                "target still moving: {velocity:?}"
            );
            distances.push(position.z - start.z);
        }
        assert!(distances[1] > 0.0);
        assert!(
            distances[1] < distances[0] * 0.65,
            "old/default post-hit travel: {distances:?}"
        );
    }

    #[test]
    fn glancing_hit_preserves_tangential_motion_and_reasonable_energy() {
        let mut app = simulation();
        app.world_mut().resource_mut::<PhysicsTuning>().curl = 0.0;
        let (target, _) = stone_at(
            &mut app,
            Vec3::new(STONE_RADIUS, RELEASE.y, -19.8),
            Vec3::ZERO,
        );
        step(&mut app, 0.1);
        let shooter = launch(&mut app, 3.0, 0.0);
        step(&mut app, 0.4);
        let incoming = app.world().get::<LinearVelocity>(shooter).unwrap().0;
        let outgoing = app.world().get::<LinearVelocity>(target).unwrap().0;
        assert!(
            incoming.x < -0.4 && incoming.z > 0.3,
            "shooter {incoming:?}"
        );
        assert!(outgoing.x > 0.4 && outgoing.z > 1.0, "target {outgoing:?}");
        assert!(incoming.length_squared() + outgoing.length_squared() < 9.2);
    }

    #[test]
    fn touching_group_transmits_a_takeout_without_explosive_energy() {
        let mut app = simulation();
        app.world_mut().resource_mut::<PhysicsTuning>().curl = 0.0;
        let (first, _) = stone_at(&mut app, Vec3::new(0.0, RELEASE.y, -19.4), Vec3::ZERO);
        let (second, _) = stone_at(
            &mut app,
            Vec3::new(0.0, RELEASE.y, -19.4 + 2.0 * STONE_RADIUS),
            Vec3::ZERO,
        );
        step(&mut app, 0.1);
        let shooter = launch(&mut app, MAX_SHOT_SPEED, 0.0);
        step(&mut app, 0.6);
        let velocities = [shooter, first, second]
            .map(|stone| app.world().get::<LinearVelocity>(stone).unwrap().0);
        assert!(velocities[2].z > 1.5, "takeout velocities {velocities:?}");
        assert!(velocities.iter().all(|velocity| velocity.is_finite()));
        let energy = velocities
            .iter()
            .map(|velocity| velocity.length_squared())
            .sum::<f32>();
        assert!(
            energy <= MAX_SHOT_SPEED.powi(2) * 1.05,
            "takeout energy {energy}: {velocities:?}"
        );
        let positions =
            [shooter, first, second].map(|stone| app.world().get::<Position>(stone).unwrap().0);
        assert!(positions[0].z < positions[1].z && positions[1].z < positions[2].z);
    }

    #[test]
    fn default_draw_stops_near_the_house_with_mirrored_curl_in_natural_time() {
        let mut endings = Vec::new();
        for spin in [-0.8, 0.8] {
            let mut app = simulation();
            let stone = launch(&mut app, 4.79, spin);
            step(&mut app, 12.0);
            assert!(app.world().resource::<Practice>().in_flight);
            step(&mut app, 7.0);
            let position = app.world().get::<Position>(stone).unwrap().0;
            let velocity = app.world().get::<LinearVelocity>(stone).unwrap().0;
            assert!(
                position.x.abs() > 0.8 && position.x.abs() < 1.3,
                "draw {position:?}"
            );
            assert!((position.z - TEE_Z).abs() < 1.0, "draw {position:?}");
            assert!(velocity.length() < 0.02, "rest velocity {velocity:?}");
            assert!(!app.world().resource::<Practice>().in_flight);
            endings.push(position);
        }
        assert!((endings[0].x + endings[1].x).abs() < 0.04);
        assert!((endings[0].z - endings[1].z).abs() < 0.04);
    }

    #[test]
    fn sweeping_travels_farther_with_less_deviation() {
        let mut samples = Vec::new();
        for sweeping in [false, true] {
            let mut app = simulation();
            let stone = launch(&mut app, 3.04, 0.8);
            app.world_mut().resource_mut::<SweepInput>().held = sweeping;
            step(&mut app, 15.0);
            samples.push(app.world().get::<Position>(stone).unwrap().0);
        }
        assert!(samples[1].z > samples[0].z + 2.0, "positions {samples:?}");
        assert!(
            samples[1].x.abs() < samples[0].x.abs(),
            "positions {samples:?}"
        );
    }

    #[test]
    fn first_stone_contact_disables_sweeping_for_the_whole_shot() {
        let mut app = simulation();
        app.world_mut().resource_mut::<PhysicsTuning>().curl = 0.0;
        stone_at(&mut app, Vec3::new(0.0, RELEASE.y, -19.8), Vec3::ZERO);
        step(&mut app, 0.1);
        launch(&mut app, 3.0, 0.0);
        app.world_mut().resource_mut::<SweepInput>().held = true;
        assert!(app.world().resource::<Practice>().sweep_allowed);
        step(&mut app, 0.4);
        assert!(!app.world().resource::<Practice>().sweep_allowed);
        assert!(!app.world().resource::<SweepInput>().held);
        step(&mut app, 0.5);
        assert!(!app.world().resource::<Practice>().sweep_allowed);
    }

    #[test]
    fn airborne_stone_falls_without_ice_forces_then_lands() {
        let mut app = simulation();
        let (stone, _) = stone_at(&mut app, Vec3::new(0.0, 1.2, 0.0), Vec3::Z * 2.0);
        app.world_mut()
            .entity_mut(stone)
            .insert(AngularVelocity(Vec3::Y * 0.8));
        step(&mut app, 0.2);
        let air_velocity = app.world().get::<LinearVelocity>(stone).unwrap().0;
        let air_spin = app.world().get::<AngularVelocity>(stone).unwrap().0;
        assert!((air_velocity.z - 2.0).abs() < 0.002 && air_velocity.x.abs() < 0.002);
        assert!(air_velocity.y < -1.5);
        assert!((air_spin.y - 0.8).abs() < 0.002);
        step(&mut app, 0.8);
        let position = app.world().get::<Position>(stone).unwrap().0;
        assert!(
            position.y > 0.04 && position.y < 0.15,
            "landed {position:?}"
        );
        assert!(app.world().get::<LinearVelocity>(stone).unwrap().z < 1.99);
    }

    #[test]
    fn elevated_ramp_produces_real_vertical_and_rotational_motion() {
        let mut app = simulation();
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::cuboid(2.0, 0.15, 4.0),
            IceSurface::default(),
            Transform::from_xyz(0.0, 0.6, -5.0).with_rotation(Quat::from_rotation_x(0.25)),
            Friction::ZERO.with_combine_rule(CoefficientCombine::Min),
            Restitution::ZERO.with_combine_rule(CoefficientCombine::Min),
        ));
        let (stone, _) = stone_at(&mut app, Vec3::new(0.0, 1.25, -5.0), Vec3::ZERO);
        step(&mut app, 0.8);
        let position = app.world().get::<Position>(stone).unwrap().0;
        let rotation = app.world().get::<Rotation>(stone).unwrap().0;
        assert!(position.y > STONE_HEIGHT, "ramp {position:?}");
        assert!((position.z + 5.0).abs() > 0.05, "ramp {position:?}");
        assert!(
            (rotation * Vec3::Y).distance(Vec3::Y) > 0.05,
            "rotation {rotation:?}"
        );
    }

    #[test]
    fn boundaries_remove_whole_stones_but_bumpers_rebound_them() {
        let mut app = simulation();
        let (partial, _) = stone_at(
            &mut app,
            Vec3::new(SHEET_WIDTH / 2.0, RELEASE.y, 0.0),
            Vec3::ZERO,
        );
        let (outside, _) = stone_at(
            &mut app,
            Vec3::new(SHEET_WIDTH / 2.0 + 0.3, RELEASE.y, 1.0),
            Vec3::ZERO,
        );
        let (behind_hack, _) = stone_at(&mut app, RELEASE, Vec3::ZERO);
        step(&mut app, 0.05);
        assert!(app.world().get_entity(partial).is_ok());
        assert!(app.world().get_entity(outside).is_err());
        assert!(app.world().get_entity(behind_hack).is_ok());
        request(&mut app, GameCommand::Clear);
        request(&mut app, GameCommand::SetBoundary(BoundaryMode::Bumpers));
        let (stone, _) = stone_at(&mut app, Vec3::new(2.0, RELEASE.y, 0.0), Vec3::X * 2.0);
        step(&mut app, 0.3);
        assert!(
            app.world().get::<LinearVelocity>(stone).unwrap().x < -1.0,
            "bumper velocity {:?}",
            app.world().get::<LinearVelocity>(stone)
        );
        assert!(app.world().get::<Position>(stone).unwrap().x < SHEET_WIDTH / 2.0);
    }

    #[test]
    fn removing_delivered_stone_ends_sweeping_while_other_stones_move() {
        let mut app = simulation();
        let delivered = launch(&mut app, 3.0, 0.8);
        stone_at(&mut app, Vec3::new(0.0, RELEASE.y, 0.0), Vec3::Z);
        app.world_mut().resource_mut::<SweepInput>().held = true;
        app.world_mut().entity_mut(delivered).insert((
            Position(Vec3::new(4.0, RELEASE.y, 0.0)),
            Transform::from_xyz(4.0, RELEASE.y, 0.0),
        ));
        step(&mut app, 0.05);
        assert!(app.world().get_entity(delivered).is_err());
        assert!(app.world().resource::<Practice>().in_flight);
        assert!(!app.world().resource::<Practice>().sweep_allowed);
        assert!(!app.world().resource::<SweepInput>().held);
    }

    #[test]
    fn duplicate_launches_clear_and_undo_keep_state_consistent() {
        let mut app = simulation();
        let shot = ShotCommand {
            direction: Vec3::Z,
            speed: 3.0,
            spin: 0.8,
            color: StoneColor::Red,
        };
        app.world_mut()
            .resource_mut::<Messages<GameCommand>>()
            .write_batch([GameCommand::Launch(shot), GameCommand::Launch(shot)]);
        app.update();
        assert_eq!(
            app.world_mut().query::<&Stone>().iter(app.world()).count(),
            1
        );
        assert_eq!(app.world().resource::<Practice>().shot_count, 1);
        app.world_mut().resource_mut::<SweepInput>().held = true;
        request(&mut app, GameCommand::Undo);
        assert_eq!(
            app.world_mut().query::<&Stone>().iter(app.world()).count(),
            0
        );
        assert_eq!(app.world().resource::<Practice>().shot_count, 0);
        assert!(!app.world().resource::<Practice>().in_flight);
        assert!(!app.world().resource::<SweepInput>().held);
        launch(&mut app, 3.0, 0.8);
        app.world_mut().resource_mut::<SweepInput>().held = true;
        request(&mut app, GameCommand::Clear);
        assert_eq!(
            app.world_mut().query::<&Stone>().iter(app.world()).count(),
            0
        );
        assert_eq!(app.world().resource::<Practice>().shot_count, 0);
        assert!(!app.world().resource::<Practice>().in_flight);
        assert!(!app.world().resource::<SweepInput>().held);
        assert!(app.world().resource::<ShotHistory>().0.is_empty());
        assert!(app.world().resource::<Practice>().delivered_stone.is_none());
    }

    #[test]
    fn short_shot_blocks_delivery_until_undone_without_spawning_overlaps() {
        let mut app = simulation();
        launch(&mut app, 0.12, 0.0);
        step(&mut app, 2.0);
        assert!(!app.world().resource::<Practice>().in_flight);
        assert!(app.world().resource::<Practice>().delivery_blocked);
        request(
            &mut app,
            GameCommand::Launch(ShotCommand {
                direction: Vec3::Z,
                speed: 3.0,
                spin: 0.8,
                color: StoneColor::Red,
            }),
        );
        assert_eq!(
            app.world_mut().query::<&Stone>().iter(app.world()).count(),
            1
        );
        assert_eq!(app.world().resource::<Practice>().shot_count, 1);
        request(&mut app, GameCommand::Undo);
        assert!(!app.world().resource::<Practice>().delivery_blocked);
        launch(&mut app, 3.0, 0.8);
        assert_eq!(app.world().resource::<Practice>().shot_count, 1);
        request(&mut app, GameCommand::Clear);
        assert!(!app.world().resource::<Practice>().delivery_blocked);
    }

    #[test]
    fn undo_restores_pre_shot_stones_even_after_boundary_removal() {
        let mut app = simulation();
        let (target, id) = stone_at(&mut app, Vec3::new(0.0, RELEASE.y, TEE_Z), Vec3::ZERO);
        step(&mut app, 0.6);
        assert!(app.world().get::<Sleeping>(target).is_some());
        let original = app.world().get::<Position>(target).unwrap().0;
        launch(&mut app, MAX_SHOT_SPEED, 0.0);
        // Simulate the target leaving the playing area after the shot.
        app.world_mut().entity_mut(target).insert((
            Position(Vec3::new(4.0, RELEASE.y, TEE_Z)),
            Transform::from_xyz(4.0, RELEASE.y, TEE_Z),
        ));
        step(&mut app, 0.05);
        assert!(app.world().get_entity(target).is_err());
        request(&mut app, GameCommand::Undo);
        let mut query = app.world_mut().query::<(&Stone, &Position)>();
        let stones: Vec<_> = query.iter(app.world()).collect();
        assert_eq!(stones.len(), 1);
        assert_eq!(stones[0].0.id, id);
        assert!(stones[0].1.distance(original) < 0.01);
        assert_eq!(app.world().resource::<Practice>().shot_count, 0);
        assert!(!app.world().resource::<Practice>().in_flight);
        step(&mut app, 0.1);
        assert!(!app.world().resource::<Practice>().in_flight);
    }

    #[test]
    fn manual_placement_uses_requested_color_and_on_ice_position() {
        let mut app = simulation();
        place(&mut app, Vec3::new(1.2, 3.5, -5.0), StoneColor::Yellow);
        assert_eq!(stone_count(&mut app), 1);
        let (stone, position) = placed_stones(&mut app)[0];
        assert_eq!(stone.color, StoneColor::Yellow);
        assert!((position.x - 1.2).abs() < 0.001, "{position:?}");
        assert!((position.z + 5.0).abs() < 0.001, "{position:?}");
        // The requested height is ignored; placement uses the release height.
        assert!(
            (position.y - STONE_HEIGHT / 2.0).abs() < 0.001,
            "{position:?}"
        );
        let mut query = app
            .world_mut()
            .query::<(&LinearVelocity, &AngularVelocity)>();
        for (velocity, spin) in query.iter(app.world()) {
            assert!(velocity.0.length_squared() < 1e-6, "{velocity:?}");
            assert!(spin.0.length_squared() < 1e-6, "{spin:?}");
        }
        let practice = app.world().resource::<Practice>();
        assert!(!practice.in_flight);
        assert_eq!(practice.shot_count, 0);
        assert!(practice.delivered_stone.is_none());
        assert!(!practice.delivery_blocked);
        assert_eq!(history_len(&app), 1);
        step(&mut app, 0.5);
        assert!(!app.world().resource::<Practice>().in_flight);
        assert_eq!(stone_count(&mut app), 1);
    }

    #[test]
    fn placement_at_the_release_blocks_delivery_until_undone() {
        let mut app = simulation();
        place(&mut app, RELEASE, StoneColor::Yellow);
        assert_eq!(stone_count(&mut app), 1);
        assert!(app.world().resource::<Practice>().delivery_blocked);
        request(&mut app, GameCommand::Undo);
        assert_eq!(stone_count(&mut app), 0);
        assert_eq!(history_len(&app), 0);
        assert!(!app.world().resource::<Practice>().delivery_blocked);
        assert!(!app.world().resource::<Practice>().in_flight);
    }

    #[test]
    fn undo_after_placement_restores_previous_stones_in_reverse_order() {
        let mut app = simulation();
        place(&mut app, on_ice(0.0, -8.0), StoneColor::Red);
        place(&mut app, on_ice(1.0, -6.0), StoneColor::Yellow);
        assert_eq!(stone_count(&mut app), 2);
        assert_eq!(history_len(&app), 2);
        request(&mut app, GameCommand::Undo);
        assert_eq!(stone_count(&mut app), 1);
        assert_eq!(history_len(&app), 1);
        let (stone, _) = placed_stones(&mut app)[0];
        assert_eq!(stone.color, StoneColor::Red);
        request(&mut app, GameCommand::Undo);
        assert_eq!(stone_count(&mut app), 0);
        assert_eq!(history_len(&app), 0);
        assert!(!app.world().resource::<Practice>().in_flight);
    }

    #[test]
    fn undo_after_placement_keeps_the_launch_shot_count() {
        let mut app = simulation();
        app.world_mut().resource_mut::<PhysicsTuning>().curl = 0.0;
        launch(&mut app, 0.12, 0.0);
        step(&mut app, 2.0);
        assert!(!app.world().resource::<Practice>().in_flight);
        assert_eq!(app.world().resource::<Practice>().shot_count, 1);
        place(&mut app, on_ice(-1.5, 5.0), StoneColor::Yellow);
        assert_eq!(stone_count(&mut app), 2);
        assert_eq!(app.world().resource::<Practice>().shot_count, 1);
        request(&mut app, GameCommand::Undo);
        assert_eq!(stone_count(&mut app), 1);
        assert_eq!(app.world().resource::<Practice>().shot_count, 1);
        assert!(!app.world().resource::<Practice>().in_flight);
        assert!(app.world().resource::<Practice>().delivered_stone.is_some());
    }

    #[test]
    fn placement_rejects_overlap_but_allows_touching_stones() {
        let mut app = simulation();
        place(&mut app, on_ice(0.0, -6.0), StoneColor::Red);
        assert_eq!(stone_count(&mut app), 1);
        place(&mut app, on_ice(0.0, -6.0), StoneColor::Yellow);
        assert_eq!(stone_count(&mut app), 1);
        assert_eq!(history_len(&app), 1);
        place(
            &mut app,
            on_ice(1.5 * STONE_RADIUS, -6.0),
            StoneColor::Yellow,
        );
        assert_eq!(stone_count(&mut app), 1);
        place(
            &mut app,
            on_ice(2.0 * STONE_RADIUS, -6.0),
            StoneColor::Yellow,
        );
        assert_eq!(stone_count(&mut app), 2);
        assert_eq!(history_len(&app), 2);
    }

    #[test]
    fn placement_rejects_stones_that_are_not_fully_on_the_sheet() {
        let mut app = simulation();
        let half_width = SHEET_WIDTH / 2.0;
        let half_length = SHEET_LENGTH / 2.0;
        place(&mut app, on_ice(half_width, 0.0), StoneColor::Red);
        place(&mut app, on_ice(-half_width + 0.01, 0.0), StoneColor::Red);
        place(&mut app, on_ice(0.0, -half_length), StoneColor::Red);
        place(&mut app, on_ice(0.0, half_length), StoneColor::Red);
        place(&mut app, on_ice(0.0, BACK_Z), StoneColor::Red);
        assert_eq!(stone_count(&mut app), 0);
        assert_eq!(history_len(&app), 0);

        // Check exact edges independently: an edge contact can wake and tip a
        // previously placed body before the next request is processed.
        for position in [
            on_ice(half_width - STONE_RADIUS, 0.0),
            on_ice(-1.0, -half_length + STONE_RADIUS),
            on_ice(1.0, BACK_Z - STONE_RADIUS),
        ] {
            let mut app = simulation();
            place(&mut app, position, StoneColor::Yellow);
            assert_eq!(stone_count(&mut app), 1);
            assert_eq!(history_len(&app), 1);
        }
    }

    #[test]
    fn bumpers_boundary_allows_placement_behind_the_back_line() {
        let mut app = simulation();
        request(&mut app, GameCommand::SetBoundary(BoundaryMode::Bumpers));
        assert_eq!(
            *app.world().resource::<BoundaryMode>(),
            BoundaryMode::Bumpers
        );
        place(&mut app, on_ice(0.0, BACK_Z), StoneColor::Red);
        assert_eq!(stone_count(&mut app), 1);
        step(&mut app, 0.5);
        assert_eq!(stone_count(&mut app), 1);
    }

    #[test]
    fn placement_rejects_non_finite_positions() {
        let mut app = simulation();
        for position in [
            Vec3::new(f32::NAN, RELEASE.y, 0.0),
            Vec3::new(0.0, RELEASE.y, f32::INFINITY),
            Vec3::new(0.0, f32::NAN, 0.0),
            Vec3::new(f32::NEG_INFINITY, 0.0, f32::NAN),
        ] {
            place(&mut app, position, StoneColor::Red);
        }
        assert_eq!(stone_count(&mut app), 0);
        assert_eq!(history_len(&app), 0);
    }

    #[test]
    fn placement_is_rejected_while_a_shot_is_in_flight() {
        let mut app = simulation();
        app.world_mut().resource_mut::<PhysicsTuning>().curl = 0.0;
        launch(&mut app, 1.0, 0.0);
        assert!(app.world().resource::<Practice>().in_flight);
        place(&mut app, on_ice(-2.0, 10.0), StoneColor::Yellow);
        assert_eq!(stone_count(&mut app), 1);
        assert_eq!(history_len(&app), 1);
        step(&mut app, 30.0);
        assert!(!app.world().resource::<Practice>().in_flight);
        place(&mut app, on_ice(-2.0, 10.0), StoneColor::Yellow);
        assert_eq!(stone_count(&mut app), 2);
        assert_eq!(app.world().resource::<Practice>().shot_count, 1);
        assert_eq!(history_len(&app), 2);
    }

    #[test]
    fn same_frame_placement_requests_are_validated_in_order() {
        let mut app = simulation();
        let spot = on_ice(0.0, -8.0);
        app.world_mut()
            .resource_mut::<Messages<GameCommand>>()
            .write_batch([
                GameCommand::PlaceStone {
                    position: spot,
                    color: StoneColor::Red,
                },
                GameCommand::PlaceStone {
                    position: spot,
                    color: StoneColor::Yellow,
                },
            ]);
        app.update();
        assert_eq!(stone_count(&mut app), 1);
        assert_eq!(history_len(&app), 1);
        assert_eq!(placed_stones(&mut app)[0].0.color, StoneColor::Red);

        let mut app = simulation();
        app.world_mut()
            .resource_mut::<Messages<GameCommand>>()
            .write_batch([
                GameCommand::PlaceStone {
                    position: on_ice(0.0, -8.0),
                    color: StoneColor::Red,
                },
                GameCommand::PlaceStone {
                    position: on_ice(0.9, -8.0),
                    color: StoneColor::Yellow,
                },
                GameCommand::PlaceStone {
                    position: on_ice(0.0, -40.0),
                    color: StoneColor::Red,
                },
            ]);
        app.update();
        assert_eq!(stone_count(&mut app), 2);
        assert_eq!(history_len(&app), 2);
        let stones = placed_stones(&mut app);
        assert_eq!(stones[0].0.color, StoneColor::Red);
        assert_eq!(stones[1].0.color, StoneColor::Yellow);
        assert_eq!(app.world().resource::<Practice>().shot_count, 0);
        assert!(!app.world().resource::<Practice>().in_flight);
    }

    #[test]
    fn curl_does_not_add_energy_or_start_a_resting_stone() {
        let tuning = PhysicsTuning {
            drag: 0.0,
            ..default()
        };
        let mut velocity = Vec3::Z * 2.0;
        let mut spin = Vec3::Y * 0.8;
        for _ in 0..1200 {
            slide_on_surface(
                &mut velocity,
                &mut spin,
                Vec3::Y,
                IceSurface::default(),
                &tuning,
                false,
                1.0 / 120.0,
            );
        }
        assert!((velocity.length() - 2.0).abs() < 0.0001);
        velocity = Vec3::ZERO;
        slide_on_surface(
            &mut velocity,
            &mut spin,
            Vec3::Y,
            IceSurface::default(),
            &tuning,
            false,
            1.0 / 120.0,
        );
        assert_eq!(velocity, Vec3::ZERO);
    }
}
