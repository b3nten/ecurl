//! Primitive-only presentation. All stone motion belongs to the simulation.
// Explicit query filters keep Bevy's mutable component accesses disjoint.
#![allow(clippy::type_complexity)]

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::{
    camera::ScalingMode, core_pipeline::tonemapping::Tonemapping, prelude::*, window::PrimaryWindow,
};

use crate::model::*;

/// Input projects through the active camera using absolute logical window coordinates.
#[derive(Component)]
pub struct GameCamera(pub ViewMode);

#[derive(Resource, Default)]
struct DeliveryCameraTracking {
    stone_id: Option<u64>,
    offset: Vec3,
}

#[derive(Component)]
struct Broom;
#[derive(Component)]
struct BroomBeacon;
#[derive(Component)]
struct DeliveryPreview;
#[derive(Component)]
struct PreviewHandle;
#[derive(Component)]
struct ShotArrow;
#[derive(Component)]
struct BumperVisual;

#[derive(Resource)]
struct StoneAssets {
    body: Handle<Mesh>,
    cap: Handle<Mesh>,
    hub: Handle<Mesh>,
    grip: Handle<Mesh>,
    leg: Handle<Mesh>,
    granite: Handle<StandardMaterial>,
    cap_material: Handle<StandardMaterial>,
    red: Handle<StandardMaterial>,
    yellow: Handle<StandardMaterial>,
}
impl StoneAssets {
    fn color(&self, color: StoneColor) -> Handle<StandardMaterial> {
        match color {
            StoneColor::Red => self.red.clone(),
            StoneColor::Yellow => self.yellow.clone(),
        }
    }
}

pub struct CurlingScenePlugin;
impl Plugin for CurlingScenePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ClearColor(Color::srgb(0.025, 0.045, 0.075)))
            .init_resource::<DeliveryCameraTracking>()
            .add_systems(Startup, setup_scene)
            .add_systems(
                Update,
                (
                    attach_stone_graphics,
                    update_camera_tracking,
                    auto_camera,
                    update_cameras,
                    update_preview,
                    update_broom,
                    update_bumpers,
                )
                    .chain()
                    .in_set(GameSet::Presentation),
            );
    }
}

fn flat_material(
    materials: &mut Assets<StandardMaterial>,
    color: Color,
) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: color,
        unlit: true,
        ..default()
    })
}

fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ice = materials.add(StandardMaterial {
        base_color: Color::srgb(0.79, 0.89, 0.91),
        perceptual_roughness: 0.38,
        reflectance: 0.22,
        ..default()
    });
    let white = flat_material(&mut materials, Color::srgb(0.91, 0.96, 0.96));
    let navy = flat_material(&mut materials, Color::srgb(0.075, 0.15, 0.23));
    let blue = flat_material(&mut materials, Color::srgb(0.17, 0.38, 0.52));
    let red = flat_material(&mut materials, Color::srgb(0.92, 0.24, 0.27));
    let cyan = flat_material(&mut materials, Color::srgb(0.22, 0.94, 0.85));
    let line = flat_material(&mut materials, Color::srgb(0.36, 0.55, 0.61));
    let deck = materials.add(StandardMaterial {
        base_color: Color::srgb(0.055, 0.095, 0.15),
        perceptual_roughness: 0.95,
        ..default()
    });
    let unit_cube = meshes.add(Cuboid::default());

    // The top of this visual slab is y=0, matching the simulation surface.
    commands.spawn((
        Name::new("Ice sheet"),
        Mesh3d(unit_cube.clone()),
        MeshMaterial3d(ice),
        Transform::from_xyz(0.0, -0.15, 0.0).with_scale(Vec3::new(SHEET_WIDTH, 0.3, SHEET_LENGTH)),
    ));
    commands.spawn((
        Name::new("Arena floor"),
        Mesh3d(unit_cube.clone()),
        MeshMaterial3d(deck.clone()),
        Transform::from_xyz(0.0, -0.35, 0.0).with_scale(Vec3::new(70.0, 0.2, 90.0)),
    ));
    for side in [-1.0, 1.0] {
        // Narrow dark aprons and mint edge strips make the sheet legible from the hack.
        commands.spawn((
            Mesh3d(unit_cube.clone()),
            MeshMaterial3d(navy.clone()),
            Transform::from_xyz(side * (SHEET_WIDTH / 2.0 + 0.22), -0.055, 0.0)
                .with_scale(Vec3::new(0.44, 0.12, SHEET_LENGTH + 0.6)),
        ));
        commands.spawn((
            Mesh3d(unit_cube.clone()),
            MeshMaterial3d(cyan.clone()),
            Transform::from_xyz(side * (SHEET_WIDTH / 2.0 + 0.035), 0.004, 0.0)
                .with_scale(Vec3::new(0.025, 0.006, SHEET_LENGTH)),
        ));
    }

    // Painted house rings use stacked thin cylinders, with no render-only colliders.
    for end in [-1.0, 1.0] {
        for (i, (radius, material)) in [
            (1.829, blue.clone()),
            (1.219, white.clone()),
            (0.610, red.clone()),
            (0.1524, white.clone()),
        ]
        .into_iter()
        .enumerate()
        {
            commands.spawn((
                Mesh3d(meshes.add(Cylinder::new(radius, 0.002).mesh().resolution(96))),
                MeshMaterial3d(material),
                Transform::from_xyz(0.0, 0.002 + i as f32 * 0.002, end * TEE_Z),
            ));
        }
        for (z, width, material) in [
            (end * HOG_Z, 0.10, red.clone()),
            (end * TEE_Z, 0.025, line.clone()),
            (end * BACK_Z, 0.025, line.clone()),
        ] {
            commands.spawn((
                Mesh3d(unit_cube.clone()),
                MeshMaterial3d(material),
                Transform::from_xyz(0.0, 0.012, z).with_scale(Vec3::new(SHEET_WIDTH, 0.003, width)),
            ));
        }
        for x in [-0.18, 0.18] {
            commands.spawn((
                Mesh3d(unit_cube.clone()),
                MeshMaterial3d(navy.clone()),
                Transform::from_xyz(x, 0.032, end * 21.0).with_scale(Vec3::new(0.12, 0.065, 0.30)),
            ));
        }
        // Short ice-side chevrons mark the hog line without extra text or textures.
        for x in [-2.63, 2.63] {
            commands.spawn((
                Mesh3d(unit_cube.clone()),
                MeshMaterial3d(red.clone()),
                Transform::from_xyz(x, 0.01, end * HOG_Z).with_scale(Vec3::new(0.18, 0.008, 0.10)),
            ));
        }
    }
    commands.spawn((
        Mesh3d(unit_cube.clone()),
        MeshMaterial3d(line.clone()),
        Transform::from_xyz(0.0, 0.011, 0.0).with_scale(Vec3::new(0.018, 0.002, SHEET_LENGTH)),
    ));

    for x in [-1.0, 1.0] {
        commands.spawn((
            BumperVisual,
            Mesh3d(unit_cube.clone()),
            MeshMaterial3d(blue.clone()),
            Transform::from_xyz(x * (SHEET_WIDTH / 2.0 + 0.10), 0.20, 0.0).with_scale(Vec3::new(
                0.20,
                0.50,
                SHEET_LENGTH + 0.40,
            )),
            Visibility::Hidden,
        ));
    }
    for z in [-1.0, 1.0] {
        commands.spawn((
            BumperVisual,
            Mesh3d(unit_cube.clone()),
            MeshMaterial3d(blue.clone()),
            Transform::from_xyz(0.0, 0.20, z * (SHEET_LENGTH / 2.0 + 0.10)).with_scale(Vec3::new(
                SHEET_WIDTH,
                0.50,
                0.20,
            )),
            Visibility::Hidden,
        ));
    }

    let stone_assets = StoneAssets {
        body: meshes.add(
            Cylinder::new(STONE_RADIUS, STONE_HEIGHT)
                .mesh()
                .resolution(40),
        ),
        cap: meshes.add(
            Cylinder::new(STONE_RADIUS * 0.89, 0.016)
                .mesh()
                .resolution(40),
        ),
        hub: meshes.add(Cylinder::new(0.080, 0.012).mesh().resolution(32)),
        grip: meshes.add(Cuboid::new(0.145, 0.025, 0.034)),
        leg: meshes.add(Cuboid::new(0.025, 0.042, 0.034)),
        granite: materials.add(StandardMaterial {
            base_color: Color::srgb(0.34, 0.40, 0.45),
            metallic: 0.10,
            perceptual_roughness: 0.44,
            ..default()
        }),
        cap_material: materials.add(StandardMaterial {
            base_color: Color::srgb(0.53, 0.60, 0.64),
            metallic: 0.12,
            perceptual_roughness: 0.5,
            ..default()
        }),
        red: materials.add(StandardMaterial {
            base_color: Color::srgb(0.98, 0.19, 0.22),
            perceptual_roughness: 0.35,
            ..default()
        }),
        yellow: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.77, 0.10),
            perceptual_roughness: 0.35,
            ..default()
        }),
    };
    let preview = commands
        .spawn((
            Name::new("Delivery stone preview"),
            DeliveryPreview,
            Mesh3d(stone_assets.body.clone()),
            MeshMaterial3d(stone_assets.granite.clone()),
            Transform::from_translation(RELEASE),
        ))
        .id();
    add_stone_handle(&mut commands, preview, StoneColor::Red, &stone_assets, true);
    commands.insert_resource(stone_assets);

    // The broom has a grounded reticle and a raised mint beacon visible at long range.
    commands
        .spawn((
            Broom,
            Transform::from_xyz(0.0, 0.018, TEE_Z),
            Visibility::Inherited,
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(meshes.add(Annulus::new(0.22, 0.26))),
                MeshMaterial3d(cyan.clone()),
                Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
            ));
            parent.spawn((
                Mesh3d(unit_cube.clone()),
                MeshMaterial3d(cyan.clone()),
                Transform::from_xyz(0.0, 0.035, 0.0).with_scale(Vec3::new(0.25, 0.06, 0.11)),
            ));
            parent.spawn((
                Mesh3d(meshes.add(Cylinder::new(0.014, 1.15))),
                MeshMaterial3d(navy.clone()),
                Transform::from_xyz(0.0, 0.62, 0.0),
            ));
        });
    commands.spawn((
        BroomBeacon,
        Mesh3d(meshes.add(Sphere::new(0.12).mesh().uv(16, 8))),
        MeshMaterial3d(cyan.clone()),
        Transform::from_xyz(0.0, 1.24, TEE_Z),
    ));

    // The arrow is a fixed-length rigid visual, never scaled by power.
    commands
        .spawn((
            ShotArrow,
            Transform::from_translation(RELEASE),
            Visibility::Hidden,
        ))
        .with_children(|parent| {
            parent.spawn((
                Mesh3d(unit_cube.clone()),
                MeshMaterial3d(cyan.clone()),
                Transform::from_xyz(0.0, 0.018, ARROW_LENGTH * 0.5).with_scale(Vec3::new(
                    0.042,
                    0.018,
                    ARROW_LENGTH,
                )),
            ));
            for side in [-1.0, 1.0] {
                parent.spawn((
                    Mesh3d(unit_cube.clone()),
                    MeshMaterial3d(cyan.clone()),
                    Transform::from_xyz(side * 0.16, 0.018, ARROW_LENGTH - 0.16)
                        .with_rotation(Quat::from_rotation_y(-side * PI / 4.0))
                        .with_scale(Vec3::new(0.045, 0.018, 0.46)),
                ));
            }
        });

    commands.spawn((
        DirectionalLight {
            illuminance: 7_000.0,
            ..default()
        },
        Transform::from_xyz(-4.0, 12.0, -8.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.80, 0.90, 1.0),
        brightness: 420.0,
        ..default()
    });
    commands.spawn((
        Name::new("Game camera"),
        GameCamera(ViewMode::House),
        Camera3d::default(),
        IsDefaultUiCamera,
        Tonemapping::None,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: 6.2,
                min_height: 10.6,
            },
            near: 0.1,
            far: 100.0,
            ..OrthographicProjection::default_3d()
        }),
        // +Z points up the screen, matching the shot's direction.
        Transform::from_xyz(0.0, 20.0, 15.2).looking_at(Vec3::new(0.0, 0.0, 15.2), Vec3::Z),
    ));
}

fn add_stone_handle(
    commands: &mut Commands,
    entity: Entity,
    color: StoneColor,
    assets: &StoneAssets,
    preview: bool,
) {
    commands.entity(entity).with_children(|parent| {
        parent.spawn((
            Mesh3d(assets.cap.clone()),
            MeshMaterial3d(assets.cap_material.clone()),
            Transform::from_xyz(0.0, STONE_HEIGHT / 2.0 + 0.001, 0.0),
        ));
        let tint = assets.color(color);
        let hub = parent
            .spawn((
                Mesh3d(assets.hub.clone()),
                MeshMaterial3d(tint.clone()),
                Transform::from_xyz(0.0, STONE_HEIGHT / 2.0 + 0.015, 0.0),
            ))
            .id();
        let grip = parent
            .spawn((
                Mesh3d(assets.grip.clone()),
                MeshMaterial3d(tint.clone()),
                Transform::from_xyz(0.0, STONE_HEIGHT / 2.0 + 0.056, 0.0),
            ))
            .id();
        if preview {
            parent.commands().entity(hub).insert(PreviewHandle);
            parent.commands().entity(grip).insert(PreviewHandle);
        }
        for x in [-0.06, 0.06] {
            let leg = parent
                .spawn((
                    Mesh3d(assets.leg.clone()),
                    MeshMaterial3d(tint.clone()),
                    Transform::from_xyz(x, STONE_HEIGHT / 2.0 + 0.034, 0.0),
                ))
                .id();
            if preview {
                parent.commands().entity(leg).insert(PreviewHandle);
            }
        }
    });
}

fn attach_stone_graphics(
    mut commands: Commands,
    assets: Res<StoneAssets>,
    stones: Query<(Entity, &Stone), Added<Stone>>,
) {
    for (entity, stone) in &stones {
        commands.entity(entity).insert((
            Mesh3d(assets.body.clone()),
            MeshMaterial3d(assets.granite.clone()),
        ));
        add_stone_handle(&mut commands, entity, stone.color, &assets, false);
    }
}

fn auto_camera(
    practice: Res<Practice>,
    mut aim: ResMut<AimState>,
    stones: Query<(&Stone, &Transform)>,
) {
    if !practice.in_flight || aim.manual_camera || aim.view == ViewMode::House {
        return;
    }
    if stones.iter().any(|(stone, transform)| {
        Some(stone.id) == practice.delivered_stone && transform.translation.z >= HOG_Z
    }) {
        aim.view = ViewMode::House;
    }
}

fn update_camera_tracking(
    practice: Res<Practice>,
    time: Res<Time>,
    stones: Query<(&Stone, &Transform)>,
    mut tracking: ResMut<DeliveryCameraTracking>,
) {
    if !practice.in_flight {
        *tracking = DeliveryCameraTracking::default();
        return;
    }
    let Some(stone_id) = practice.delivered_stone else {
        return;
    };
    if tracking.stone_id != Some(stone_id) {
        tracking.stone_id = Some(stone_id);
        tracking.offset = Vec3::ZERO;
    }
    let Some((_, transform)) = stones.iter().find(|(stone, _)| stone.id == stone_id) else {
        // A removed shooter must not redirect the camera toward another moving stone.
        return;
    };
    let displacement = transform.translation - RELEASE;
    let target = Vec3::new(displacement.x, 0.0, displacement.z);
    // Short, frame-rate independent smoothing follows interpolated stone movement.
    let blend = 1.0 - (-12.0 * time.delta_secs()).exp();
    tracking.offset = tracking.offset.lerp(target, blend);
}

fn update_cameras(
    aim: Res<AimState>,
    tracking: Res<DeliveryCameraTracking>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cameras: Query<(
        &mut GameCamera,
        &mut Camera,
        &mut Projection,
        &mut Transform,
    )>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let compact = window.height() < 600.0 || window.width() > window.height();
    let (top, bottom) = if compact {
        (56.0, 176.0)
    } else {
        (84.0, 236.0)
    };
    let full_height = window.height().max(1.0);
    let play_height = (full_height - top - bottom).max(1.0);
    let aspect = window.width().max(1.0) / play_height;
    for (mut kind, mut camera, mut projection, mut transform) in &mut cameras {
        kind.0 = aim.view;
        camera.is_active = true;
        // Render behind the full-window HUD, framing cues in its uncovered play region.
        // Opaque panels cover the scene above and below that region.
        camera.viewport = None;
        if kind.0 == ViewMode::Hack {
            if !matches!(*projection, Projection::Perspective(_)) {
                *projection = Projection::Perspective(PerspectiveProjection {
                    near: 0.05,
                    far: 100.0,
                    ..default()
                });
            }
            // Raise the view over the sheet and look farther ahead while keeping the stone clear of the HUD.
            let play_fov = (2.0 * (0.65 / aspect.max(0.75)).atan())
                .clamp(14.0_f32.to_radians(), 45.0_f32.to_radians());
            let height = 2.8 * (play_fov / 45.0_f32.to_radians());
            let half_tan = (play_fov * 0.5).tan();
            let fov = 2.0 * (half_tan * full_height / play_height).atan();
            let pitch = (height / 9.0).atan() + ((bottom - top) * half_tan / play_height).atan();
            let target_z = -26.0 + height / pitch.tan();
            *transform = Transform::from_xyz(0.0, height, -26.0)
                .looking_at(Vec3::new(0.0, 0.0, target_z), Vec3::Y);
            transform.translation += tracking.offset;
            if let Projection::Perspective(ref mut p) = *projection {
                p.fov = fov;
            }
        } else {
            if !matches!(*projection, Projection::Orthographic(_)) {
                *projection = Projection::Orthographic(OrthographicProjection {
                    near: 0.1,
                    far: 100.0,
                    ..OrthographicProjection::default_3d()
                });
            }
            // Fit the house and guard area, offsetting the center for the asymmetric HUD.
            let play_world_height = 10.6_f32.max(6.2 / aspect);
            let world_height = play_world_height * full_height / play_height;
            let center_z = 15.2 + world_height * (top - bottom) / (2.0 * full_height);
            *transform = Transform::from_xyz(0.0, 20.0, center_z)
                .looking_at(Vec3::new(0.0, 0.0, center_z), Vec3::Z);
            if let Projection::Orthographic(ref mut p) = *projection {
                p.scaling_mode = ScalingMode::FixedVertical {
                    viewport_height: world_height,
                };
            }
        }
    }
}

fn update_preview(
    aim: Res<AimState>,
    practice: Res<Practice>,
    assets: Res<StoneAssets>,
    mut preview: Query<
        (&mut Visibility, &mut Transform),
        (With<DeliveryPreview>, Without<ShotArrow>),
    >,
    mut handles: Query<&mut MeshMaterial3d<StandardMaterial>, With<PreviewHandle>>,
    mut arrows: Query<
        (&mut Visibility, &mut Transform),
        (With<ShotArrow>, Without<DeliveryPreview>),
    >,
) {
    for (mut visibility, mut transform) in &mut preview {
        *visibility = if practice.in_flight {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        transform.translation =
            RELEASE - aim.direction() * if aim.dragging { aim.power * 0.6 } else { 0.0 };
        transform.rotation = Quat::from_rotation_y(aim.yaw);
    }
    for mut material in &mut handles {
        material.0 = assets.color(aim.color);
    }
    for (mut visibility, mut transform) in &mut arrows {
        *visibility = if aim.dragging && !practice.in_flight {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        transform.translation = RELEASE;
        transform.rotation = Quat::from_rotation_y(aim.yaw);
    }
}

fn update_broom(
    aim: Res<AimState>,
    time: Res<Time>,
    mut brooms: Query<&mut Transform, (With<Broom>, Without<BroomBeacon>)>,
    mut beacons: Query<(&mut Transform, &mut Visibility), (With<BroomBeacon>, Without<Broom>)>,
) {
    for mut transform in &mut brooms {
        transform.translation = Vec3::new(aim.broom.x, 0.018, aim.broom.z);
    }
    for (mut transform, mut visibility) in &mut beacons {
        transform.translation = Vec3::new(aim.broom.x, 1.24, aim.broom.z);
        let pulse = 1.0 + (time.elapsed_secs() * 2.0).sin() * 0.08;
        transform.scale = Vec3::splat(if aim.view == ViewMode::Hack {
            4.0 * pulse
        } else {
            1.0
        });
        *visibility = if aim.view == ViewMode::Hack {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

fn update_bumpers(
    boundary: Res<BoundaryMode>,
    mut bumpers: Query<&mut Visibility, With<BumperVisual>>,
) {
    if !boundary.is_changed() {
        return;
    }
    for mut visibility in &mut bumpers {
        *visibility = if *boundary == BoundaryMode::Bumpers {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::window::WindowResolution;
    use std::time::Duration;

    fn camera_app(width: u32, height: u32) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(GameModelPlugin)
            .init_resource::<Time>()
            .init_resource::<DeliveryCameraTracking>()
            .add_systems(
                Update,
                (update_camera_tracking, auto_camera, update_cameras).chain(),
            );
        app.world_mut().spawn((
            Window {
                resolution: WindowResolution::new(width, height),
                ..default()
            },
            PrimaryWindow,
        ));
        let camera = app
            .world_mut()
            .spawn((
                GameCamera(ViewMode::House),
                Camera3d::default(),
                Transform::default(),
            ))
            .id();
        app.world_mut().resource_mut::<AimState>().view = ViewMode::Hack;
        app.update();
        (app, camera)
    }

    fn advance(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));
        app.update();
    }

    fn screen_position(app: &App, camera: Entity, point: Vec3, size: Vec2) -> Vec2 {
        let transform = app.world().get::<Transform>(camera).unwrap();
        let mut projection = app.world().get::<Projection>(camera).unwrap().clone();
        projection.update(size.x, size.y);
        let clip =
            projection.get_clip_from_view() * transform.to_matrix().inverse() * point.extend(1.0);
        assert!(clip.w > 0.0, "point must be in front of the camera");
        let ndc = clip.truncate() / clip.w;
        Vec2::new((ndc.x + 1.0) * size.x * 0.5, (1.0 - ndc.y) * size.y * 0.5)
    }

    #[test]
    fn delivery_camera_tracks_only_the_delivered_id_and_holds_when_removed() {
        let (mut app, camera) = camera_app(375, 667);
        let initial = app.world().get::<Transform>(camera).unwrap().translation;
        let shooter = app
            .world_mut()
            .spawn((
                Stone {
                    id: 7,
                    color: StoneColor::Red,
                },
                Transform::from_translation(RELEASE),
            ))
            .id();
        app.world_mut().spawn((
            Stone {
                id: 99,
                color: StoneColor::Yellow,
            },
            Transform::from_xyz(-1.0, RELEASE.y, HOG_Z + 1.0),
        ));
        {
            let mut practice = app.world_mut().resource_mut::<Practice>();
            practice.in_flight = true;
            practice.delivered_stone = Some(7);
        }
        advance(&mut app);
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            initial
        );
        assert_eq!(app.world().resource::<AimState>().view, ViewMode::Hack);

        app.world_mut()
            .get_mut::<Transform>(shooter)
            .unwrap()
            .translation += Vec3::new(0.4, 0.0, 8.0);
        advance(&mut app);
        let followed = *app.world().get::<Transform>(camera).unwrap();
        assert!((followed.translation - initial - Vec3::new(0.4, 0.0, 8.0)).length() < 0.001);
        app.world_mut().despawn(shooter);
        app.world_mut().resource_mut::<Practice>().delivered_stone = None;
        advance(&mut app);
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            followed.translation
        );
        assert_eq!(app.world().resource::<AimState>().view, ViewMode::Hack);
    }

    #[test]
    fn flight_end_resets_camera_even_with_an_old_delivered_id() {
        let (mut app, camera) = camera_app(375, 667);
        let initial = app.world().get::<Transform>(camera).unwrap().translation;
        app.world_mut().spawn((
            Stone {
                id: 7,
                color: StoneColor::Red,
            },
            Transform::from_translation(RELEASE + Vec3::Z * 9.0),
        ));
        {
            let mut practice = app.world_mut().resource_mut::<Practice>();
            practice.in_flight = true;
            practice.delivered_stone = Some(7);
        }
        advance(&mut app);
        assert!(app.world().get::<Transform>(camera).unwrap().translation.z > initial.z + 8.9);
        // Undo restores an old ID; settling and clear also terminate flight.
        app.world_mut().resource_mut::<Practice>().in_flight = false;
        advance(&mut app);
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            initial
        );
        assert!(
            app.world()
                .resource::<DeliveryCameraTracking>()
                .stone_id
                .is_none()
        );

        app.world_mut().spawn((
            Stone {
                id: 8,
                color: StoneColor::Yellow,
            },
            Transform::from_translation(RELEASE),
        ));
        {
            let mut practice = app.world_mut().resource_mut::<Practice>();
            practice.in_flight = true;
            practice.delivered_stone = Some(8);
        }
        advance(&mut app);
        assert_eq!(
            app.world().get::<Transform>(camera).unwrap().translation,
            initial
        );
    }

    #[test]
    fn far_hog_line_switches_to_house_unless_manually_overridden() {
        let (mut app, camera) = camera_app(375, 667);
        let shooter = app
            .world_mut()
            .spawn((
                Stone {
                    id: 7,
                    color: StoneColor::Red,
                },
                Transform::from_xyz(0.0, RELEASE.y, HOG_Z - 0.01),
            ))
            .id();
        {
            let mut practice = app.world_mut().resource_mut::<Practice>();
            practice.in_flight = true;
            practice.delivered_stone = Some(7);
        }
        advance(&mut app);
        assert_eq!(app.world().resource::<AimState>().view, ViewMode::Hack);
        app.world_mut()
            .get_mut::<Transform>(shooter)
            .unwrap()
            .translation
            .z = HOG_Z;
        advance(&mut app);
        assert_eq!(app.world().resource::<AimState>().view, ViewMode::House);
        assert!(matches!(
            app.world().get::<Projection>(camera),
            Some(Projection::Orthographic(_))
        ));
        {
            let mut aim = app.world_mut().resource_mut::<AimState>();
            aim.view = ViewMode::Hack;
            aim.manual_camera = true;
        }
        advance(&mut app);
        assert_eq!(app.world().resource::<AimState>().view, ViewMode::Hack);
        assert!(matches!(
            app.world().get::<Projection>(camera),
            Some(Projection::Perspective(_))
        ));
    }

    #[test]
    fn delivery_cues_fit_uncovered_phone_and_desktop_regions() {
        for (width, height) in [(375, 667), (390, 844), (568, 320), (844, 390), (1280, 800)] {
            let (app, camera) = camera_app(width, height);
            let size = Vec2::new(width as f32, height as f32);
            let (top, bottom) = if height < 600 || width > height {
                (56.0, 176.0)
            } else {
                (84.0, 236.0)
            };
            for point in [
                RELEASE,
                RELEASE - Vec3::Z * 0.6,
                RELEASE + Vec3::Z * ARROW_LENGTH,
                Vec3::new(-2.2, 0.018, TEE_Z),
                Vec3::new(2.2, 1.24, TEE_Z),
            ] {
                let position = screen_position(&app, camera, point, size);
                assert!(
                    position.x > 0.0 && position.x < size.x,
                    "{size}: {position}"
                );
                assert!(
                    position.y > top && position.y < size.y - bottom,
                    "{size}: {position}"
                );
            }
        }
    }
}
