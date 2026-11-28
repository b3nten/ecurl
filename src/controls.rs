//! Touch and mouse delivery controls, and the practice HUD.
// Bevy exposes each ECS query/resource as a system parameter; these signatures are intentional.
#![allow(clippy::too_many_arguments, clippy::type_complexity)]
use bevy::{
    input::touch::{TouchInput, TouchPhase, Touches},
    prelude::*,
    text::FontSize,
    window::{PrimaryWindow, WindowFocused},
};

use crate::{model::*, scene::GameCamera};

const NAVY: Color = Color::srgb(0.035, 0.075, 0.13);
const PANEL: Color = Color::srgb(0.06, 0.12, 0.19);
const BUTTON: Color = Color::srgb(0.105, 0.19, 0.27);
const CYAN: Color = Color::srgb(0.12, 0.78, 0.88);
const INK: Color = Color::srgb(0.8, 0.9, 0.95);
const DEAD_ZONE: f32 = 10.0;
const PULL_BOTTOM_MARGIN: f32 = 24.0;

pub struct CurlingControlsPlugin;
impl Plugin for CurlingControlsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PointerState>()
            .init_resource::<SelectedPreset>()
            .add_systems(Startup, setup_ui)
            .add_systems(
                Update,
                (ui_actions, pointer_input).chain().in_set(GameSet::Input),
            )
            .add_systems(
                Update,
                (present_ui, placement_preview).in_set(GameSet::Presentation),
            );
    }
}

#[derive(Resource, Default)]
struct SelectedPreset(Preset);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerId {
    Mouse,
    Touch(u64),
}
#[derive(Clone, Copy)]
enum DragKind {
    Broom,
    Place(Option<Vec3>),
    Delivery,
}
#[derive(Clone, Copy)]
struct ActiveDrag {
    id: PointerId,
    origin: Vec2,
    current: Vec2,
    viewport: Vec2,
    kind: DragKind,
}
#[derive(Resource, Default)]
struct PointerState {
    active: Option<ActiveDrag>,
    placing: bool,
    // Browsers can emit compatibility mouse events after a touch.
    last_touch: Option<f64>,
    sweep_canceled: bool,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum UiAction {
    View,
    Curl,
    Color,
    Sweep,
    Undo,
    Clear,
    Preset,
    Place,
    Boundary,
    Tune,
    Cancel,
    DragDown,
    DragUp,
    CurlDown,
    CurlUp,
    BounceDown,
    BounceUp,
    SweepDown,
    SweepUp,
    Defaults,
}
#[derive(Component)]
enum UiLabel {
    Action(UiAction),
    Status,
    Hint,
    Power,
    Drag,
    Curl,
    Bounce,
    Sweep,
}
#[derive(Component)]
enum Region {
    Header,
    Hint,
    Bottom,
    BottomStatus,
    Tuning,
    PowerBadge,
    PowerFill,
}

fn text(label: impl Into<String>, size: f32) -> (Text, TextFont, TextColor) {
    (
        Text::new(label),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(INK),
    )
}
fn row() -> Node {
    Node {
        width: percent(100),
        height: px(48),
        flex_shrink: 0.0,
        column_gap: px(6),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn button(parent: &mut ChildSpawnerCommands, action: UiAction, label: &str) {
    parent
        .spawn((
            Button,
            action,
            Node {
                height: px(48),
                min_width: px(48),
                flex_basis: px(0),
                flex_grow: 1.0,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(px(4)),
                border_radius: BorderRadius::all(px(9)),
                ..default()
            },
            BackgroundColor(BUTTON),
        ))
        .with_children(|parent| {
            parent.spawn((text(label, 13.0), UiLabel::Action(action)));
        });
}
fn tuning_row(parent: &mut ChildSpawnerCommands, label: UiLabel, down: UiAction, up: UiAction) {
    parent.spawn(row()).with_children(|parent| {
        parent.spawn((
            text("", 15.0),
            label,
            Node {
                flex_grow: 2.8,
                ..default()
            },
        ));
        button(parent, down, "-");
        button(parent, up, "+");
    });
}

fn setup_ui(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                right: px(0),
                height: px(84),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(px(16), px(8)),
                row_gap: px(1),
                ..default()
            },
            BackgroundColor(NAVY),
            Region::Header,
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("E C U R L"),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                TextColor(CYAN),
            ));
            parent.spawn((text("", 13.0), UiLabel::Status));
            parent.spawn((text("", 12.0), UiLabel::Hint, Region::Hint));
        });
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(0),
                left: px(0),
                right: px(0),
                height: px(236),
                padding: UiRect::axes(px(10), px(8)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                ..default()
            },
            BackgroundColor(NAVY),
            Region::Bottom,
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Node {
                        width: percent(100),
                        height: px(52),
                        flex_shrink: 0.0,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    Region::BottomStatus,
                ))
                .with_children(|parent| {
                    parent.spawn((text("", 16.0), UiLabel::Power));
                });
            parent.spawn(row()).with_children(|parent| {
                button(parent, UiAction::View, "Deliver");
                button(parent, UiAction::Curl, "Curl CW");
                button(parent, UiAction::Color, "Red");
                button(parent, UiAction::Sweep, "SWEEP");
            });
            parent.spawn(row()).with_children(|parent| {
                button(parent, UiAction::Undo, "Undo");
                button(parent, UiAction::Clear, "Clear");
                button(parent, UiAction::Preset, "Empty setup");
                button(parent, UiAction::Place, "Place rocks");
            });
            parent.spawn(row()).with_children(|parent| {
                button(parent, UiAction::Boundary, "Remove out");
                button(parent, UiAction::Tune, "Ice tuning");
                button(parent, UiAction::Cancel, "Cancel");
            });
        });
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: px(100),
                left: px(12),
                right: px(12),
                max_width: px(520),
                height: px(296),
                display: Display::None,
                padding: UiRect::all(px(12)),
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                border_radius: BorderRadius::all(px(14)),
                ..default()
            },
            BackgroundColor(PANEL),
            GlobalZIndex(20),
            Region::Tuning,
        ))
        .with_children(|parent| {
            parent.spawn(row()).with_children(|parent| {
                parent.spawn((
                    text("ICE TUNING", 16.0),
                    Node {
                        flex_grow: 2.0,
                        ..default()
                    },
                ));
                button(parent, UiAction::Defaults, "Reset");
                button(parent, UiAction::Tune, "Close");
            });
            tuning_row(parent, UiLabel::Drag, UiAction::DragDown, UiAction::DragUp);
            tuning_row(parent, UiLabel::Curl, UiAction::CurlDown, UiAction::CurlUp);
            tuning_row(
                parent,
                UiLabel::Bounce,
                UiAction::BounceDown,
                UiAction::BounceUp,
            );
            tuning_row(
                parent,
                UiLabel::Sweep,
                UiAction::SweepDown,
                UiAction::SweepUp,
            );
        });
    // A small meter beside the world-space arrow; it never changes arrow length.
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: px(14),
                height: px(94),
                display: Display::None,
                padding: UiRect::all(px(3)),
                justify_content: JustifyContent::End,
                flex_direction: FlexDirection::Column,
                border_radius: BorderRadius::all(px(6)),
                ..default()
            },
            BackgroundColor(PANEL),
            Region::PowerBadge,
        ))
        .with_children(|parent| {
            parent.spawn((
                Node {
                    width: percent(100),
                    height: percent(0),
                    border_radius: BorderRadius::all(px(3)),
                    ..default()
                },
                BackgroundColor(CYAN),
                Region::PowerFill,
            ));
        });
}

fn locked(action: UiAction, practice: &Practice) -> bool {
    practice.in_flight
        && !matches!(
            action,
            UiAction::View | UiAction::Sweep | UiAction::Undo | UiAction::Clear | UiAction::Cancel
        )
}
fn cancel_drag(pointer: &mut PointerState, aim: &mut AimState) {
    pointer.active = None;
    aim.dragging = false;
    aim.power = 0.0;
}

fn ui_actions(
    buttons: Query<(&UiAction, &Interaction), Changed<Interaction>>,
    all_buttons: Query<(&UiAction, &Interaction, &ComputedNode, &UiGlobalTransform)>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    touches: Res<Touches>,
    time: Res<Time<Real>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    practice: Res<Practice>,
    boundary: Res<BoundaryMode>,
    mut aim: ResMut<AimState>,
    mut tuning: ResMut<PhysicsTuning>,
    mut sweep: ResMut<SweepInput>,
    mut pointer: ResMut<PointerState>,
    mut preset: ResMut<SelectedPreset>,
    mut commands: MessageWriter<GameCommand>,
) {
    let focused = windows.single().is_ok_and(|window| window.focused);
    let compatibility_mouse = mouse.pressed(MouseButton::Left)
        && touches.iter().next().is_none()
        && pointer
            .last_touch
            .is_some_and(|last| time.elapsed_secs_f64() - last < 0.5);
    let sweep_button_held = !compatibility_mouse
        && all_buttons.iter().any(|(action, interaction, _, _)| {
            *action == UiAction::Sweep && *interaction == Interaction::Pressed
        });
    if !sweep_button_held && !keys.pressed(KeyCode::Space) {
        pointer.sweep_canceled = false;
    }
    sweep.held = !pointer.sweep_canceled
        && focused
        && practice.in_flight
        && practice.sweep_allowed
        && (keys.pressed(KeyCode::Space) || sweep_button_held);
    let gameplay_capture = pointer.active;
    // Crossing the footer with a captured finger must never operate its buttons.
    // A separate, newly pressed finger can explicitly cancel the active delivery.
    let secondary_cancel = gameplay_capture.is_some_and(|drag| {
        all_buttons.iter().any(|(action, _, node, transform)| {
            *action == UiAction::Cancel
                && touches.iter_just_pressed().any(|touch| {
                    drag.id != PointerId::Touch(touch.id())
                        && windows.single().is_ok_and(|window| {
                            node.contains_point(
                                *transform,
                                touch.position() * window.scale_factor(),
                            )
                        })
                })
        })
    });
    if keys.just_pressed(KeyCode::Escape) || secondary_cancel {
        cancel_drag(&mut pointer, &mut aim);
    }
    for (action, interaction) in &buttons {
        if gameplay_capture.is_some()
            || *interaction != Interaction::Pressed
            || locked(*action, &practice)
            || !focused
            || compatibility_mouse
        {
            continue;
        }
        match *action {
            UiAction::View => {
                cancel_drag(&mut pointer, &mut aim);
                aim.view = match aim.view {
                    ViewMode::House => ViewMode::Hack,
                    ViewMode::Hack => ViewMode::House,
                };
                pointer.placing = false;
                aim.manual_camera = practice.in_flight;
            }
            UiAction::Place => {
                cancel_drag(&mut pointer, &mut aim);
                pointer.placing = !pointer.placing;
                if pointer.placing {
                    aim.view = ViewMode::House;
                    aim.tuning_open = false;
                }
            }
            UiAction::Curl => aim.clockwise = !aim.clockwise,
            UiAction::Color => {
                aim.color = match aim.color {
                    StoneColor::Red => StoneColor::Yellow,
                    StoneColor::Yellow => StoneColor::Red,
                }
            }
            UiAction::Undo => {
                cancel_drag(&mut pointer, &mut aim);
                commands.write(GameCommand::Undo);
            }
            UiAction::Clear => {
                cancel_drag(&mut pointer, &mut aim);
                commands.write(GameCommand::Clear);
                preset.0 = Preset::Empty;
            }
            UiAction::Preset => {
                cancel_drag(&mut pointer, &mut aim);
                preset.0 = match preset.0 {
                    Preset::Empty => Preset::Nose,
                    Preset::Nose => Preset::Angle,
                    Preset::Angle => Preset::Double,
                    Preset::Double => Preset::Empty,
                };
                commands.write(GameCommand::LoadPreset(preset.0));
            }
            UiAction::Boundary => {
                commands.write(GameCommand::SetBoundary(match *boundary {
                    BoundaryMode::Remove => BoundaryMode::Bumpers,
                    BoundaryMode::Bumpers => BoundaryMode::Remove,
                }));
            }
            UiAction::Tune => {
                cancel_drag(&mut pointer, &mut aim);
                aim.tuning_open = !aim.tuning_open;
            }
            UiAction::Cancel => cancel_drag(&mut pointer, &mut aim),
            UiAction::DragDown => tuning.drag = (tuning.drag - 0.01).max(0.02),
            UiAction::DragUp => tuning.drag = (tuning.drag + 0.01).min(0.4),
            UiAction::CurlDown => tuning.curl = (tuning.curl - 0.003).max(0.0),
            UiAction::CurlUp => tuning.curl = (tuning.curl + 0.003).min(0.09),
            UiAction::BounceDown => tuning.restitution = (tuning.restitution - 0.02).max(0.0),
            UiAction::BounceUp => tuning.restitution = (tuning.restitution + 0.02).min(1.0),
            UiAction::SweepDown => tuning.sweep_effect = (tuning.sweep_effect - 0.05).max(0.0),
            UiAction::SweepUp => tuning.sweep_effect = (tuning.sweep_effect + 0.05).min(1.0),
            UiAction::Defaults => *tuning = PhysicsTuning::default(),
            UiAction::Sweep => (),
        };
    }
}

/// Input uses CSS/logical pixels. Axes are intentionally independent.
fn map_pull(origin: Vec2, current: Vec2, viewport: Vec2) -> (f32, f32) {
    let delta = current - origin;
    if delta.length() <= DEAD_ZONE {
        return (0.0, 0.0);
    }
    // Keep the portrait pull length, but allow full power before the lower screen edge.
    let nominal_distance = viewport.min_element().max(1.0) * 0.6;
    let available_distance = (viewport.y - origin.y - PULL_BOTTOM_MARGIN).max(1.0);
    let power_distance = nominal_distance.min(available_distance).max(1.0);
    let power = (delta.y / power_distance).clamp(0.0, 1.0);
    // Cameras face +Z, so screen right is world -X. Pull opposite the shot.
    let yaw = (delta.x / (viewport.x.max(1.0) * 0.5)).clamp(-1.0, 1.0) * MAX_AIM_ANGLE;
    (power, yaw)
}
fn compact(window: &Window) -> bool {
    window.height() < 600.0 || window.width() > window.height()
}
fn over_chrome(position: Vec2, window: &Window, tuning_open: bool) -> bool {
    if tuning_open {
        return true;
    }
    let (top, bottom) = if compact(window) {
        (56.0, 176.0)
    } else {
        (84.0, 236.0)
    };
    position.y < top || position.y >= window.height() - bottom
}
/// Intersect the pointer ray with the ice without clamping off-sheet input.
fn ice_point(camera: &Camera, transform: &GlobalTransform, position: Vec2) -> Option<Vec3> {
    let ray = camera.viewport_to_world(transform, position).ok()?;
    if ray.direction.y.abs() <= 0.0001 {
        return None;
    }
    let distance = -ray.origin.y / ray.direction.y;
    (distance > 0.0).then(|| ray.origin + *ray.direction * distance)
}

fn placement_preview(pointer: Res<PointerState>, aim: Res<AimState>, mut gizmos: Gizmos) {
    let Some(ActiveDrag {
        kind: DragKind::Place(Some(position)),
        ..
    }) = pointer.active
    else {
        return;
    };
    let color = match aim.color {
        StoneColor::Red => Color::srgb(0.95, 0.2, 0.25),
        StoneColor::Yellow => Color::srgb(1.0, 0.8, 0.1),
    };
    let center = Vec3::new(position.x, 0.025, position.z);
    for i in 0..32 {
        let a = i as f32 * std::f32::consts::TAU / 32.0;
        let b = (i + 1) as f32 * std::f32::consts::TAU / 32.0;
        gizmos.line(
            center + Vec3::new(a.cos(), 0.0, a.sin()) * STONE_RADIUS,
            center + Vec3::new(b.cos(), 0.0, b.sin()) * STONE_RADIUS,
            color,
        );
    }
}

fn move_drag(
    drag: &mut ActiveDrag,
    position: Vec2,
    window: &Window,
    camera: &Camera,
    transform: &GlobalTransform,
    aim: &mut AimState,
) {
    drag.current = position;
    match drag.kind {
        DragKind::Broom => {
            if let Ok(ray) = camera.viewport_to_world(transform, position) {
                let direction = *ray.direction;
                if direction.y.abs() > 0.0001 {
                    let distance = -ray.origin.y / direction.y;
                    if distance > 0.0 {
                        let point = ray.origin + direction * distance;
                        aim.broom = Vec3::new(
                            point
                                .x
                                .clamp(-SHEET_WIDTH / 2.0 + 0.1, SHEET_WIDTH / 2.0 - 0.1),
                            0.01,
                            point
                                .z
                                .clamp(-SHEET_LENGTH / 2.0 + 0.2, SHEET_LENGTH / 2.0 - 0.2),
                        );
                    }
                }
            }
        }
        DragKind::Place(_) => {
            drag.kind = DragKind::Place(if over_chrome(position, window, aim.tuning_open) {
                None
            } else {
                ice_point(camera, transform, position)
            });
        }
        DragKind::Delivery => {
            (aim.power, aim.yaw) = map_pull(drag.origin, position, window.size());
        }
    }
}
fn start_drag(
    id: PointerId,
    position: Vec2,
    window: &Window,
    camera: &Camera,
    transform: &GlobalTransform,
    pointer: &mut PointerState,
    aim: &mut AimState,
) {
    if pointer.active.is_some() || over_chrome(position, window, aim.tuning_open) {
        return;
    }
    let kind = if aim.view == ViewMode::House {
        if pointer.placing {
            DragKind::Place(None)
        } else {
            DragKind::Broom
        }
    } else {
        let Ok(stone_position) = camera.world_to_viewport(transform, RELEASE) else {
            return;
        };
        if position.distance(stone_position) > 60.0 {
            return;
        }
        aim.dragging = true;
        aim.power = 0.0;
        DragKind::Delivery
    };
    let mut drag = ActiveDrag {
        id,
        origin: position,
        current: position,
        viewport: window.size(),
        kind,
    };
    move_drag(&mut drag, position, window, camera, transform, aim);
    pointer.active = Some(drag);
}
fn finish_drag(
    pointer: &mut PointerState,
    aim: &mut AimState,
    commands: &mut MessageWriter<GameCommand>,
) {
    if let Some(drag) = pointer.active.take() {
        match drag.kind {
            DragKind::Place(Some(position)) => {
                commands.write(GameCommand::PlaceStone {
                    position,
                    color: aim.color,
                });
            }
            DragKind::Delivery
                if drag.origin.distance(drag.current) > DEAD_ZONE && aim.power > 0.015 =>
            {
                commands.write(GameCommand::Launch(aim.shot()));
                aim.manual_camera = false;
            }
            _ => (),
        }
    }
    aim.dragging = false;
    aim.power = 0.0;
}

fn pointer_input(
    mut touches: MessageReader<TouchInput>,
    mut focus_events: MessageReader<WindowFocused>,
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&GameCamera, &Camera, &GlobalTransform)>,
    ui_buttons: Query<&Interaction, With<Button>>,
    time: Res<Time<Real>>,
    practice: Res<Practice>,
    mut pointer: ResMut<PointerState>,
    mut aim: ResMut<AimState>,
    mut sweep: ResMut<SweepInput>,
    mut commands: MessageWriter<GameCommand>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let lost_focus = focus_events.read().any(|event| !event.focused);
    if pointer
        .active
        .is_some_and(|drag| drag.viewport != window.size())
    {
        cancel_drag(&mut pointer, &mut aim);
    }
    if !window.focused || lost_focus {
        cancel_drag(&mut pointer, &mut aim);
        sweep.held = false;
        pointer.sweep_canceled = true;
        touches.clear();
        return;
    }
    if practice.in_flight {
        cancel_drag(&mut pointer, &mut aim);
        // Still consume cancellation events so sweeping cannot stick after interruption.
        for event in touches.read() {
            pointer.last_touch = Some(time.elapsed_secs_f64());
            if event.phase == TouchPhase::Canceled {
                sweep.held = false;
                pointer.sweep_canceled = true;
            }
        }
        return;
    }
    if practice.delivery_blocked && aim.view == ViewMode::Hack {
        cancel_drag(&mut pointer, &mut aim);
        touches.clear();
        return;
    }
    let Some((_, camera, transform)) = cameras
        .iter()
        .find(|(tag, camera, _)| tag.0 == aim.view && camera.is_active)
    else {
        touches.clear();
        return;
    };
    let ui_pressed = ui_buttons
        .iter()
        .any(|interaction| *interaction == Interaction::Pressed);
    for event in touches.read() {
        pointer.last_touch = Some(time.elapsed_secs_f64());
        let id = PointerId::Touch(event.id);
        match event.phase {
            TouchPhase::Started => {
                if !ui_pressed {
                    start_drag(
                        id,
                        event.position,
                        window,
                        camera,
                        transform,
                        &mut pointer,
                        &mut aim,
                    );
                }
            }
            TouchPhase::Moved => {
                if let Some(ref mut drag) = pointer.active
                    && drag.id == id
                {
                    move_drag(drag, event.position, window, camera, transform, &mut aim);
                }
            }
            TouchPhase::Ended => {
                if pointer.active.is_some_and(|drag| drag.id == id) {
                    if let Some(ref mut drag) = pointer.active {
                        move_drag(drag, event.position, window, camera, transform, &mut aim);
                    }
                    finish_drag(&mut pointer, &mut aim, &mut commands);
                }
            }
            TouchPhase::Canceled => {
                if pointer.active.is_some_and(|drag| drag.id == id) {
                    cancel_drag(&mut pointer, &mut aim);
                }
                sweep.held = false;
                pointer.sweep_canceled = true;
            }
        }
    }
    let suppress_mouse = pointer
        .last_touch
        .is_some_and(|last| time.elapsed_secs_f64() - last < 0.5)
        || pointer
            .active
            .is_some_and(|drag| matches!(drag.id, PointerId::Touch(_)));
    if suppress_mouse {
        return;
    }
    if mouse.just_pressed(MouseButton::Left)
        && !ui_pressed
        && let Some(position) = window.cursor_position()
    {
        start_drag(
            PointerId::Mouse,
            position,
            window,
            camera,
            transform,
            &mut pointer,
            &mut aim,
        );
    }
    if pointer
        .active
        .is_some_and(|drag| drag.id == PointerId::Mouse)
    {
        if let Some(position) = window.cursor_position() {
            if let Some(ref mut drag) = pointer.active {
                move_drag(drag, position, window, camera, transform, &mut aim);
            }
            if mouse.just_released(MouseButton::Left) {
                finish_drag(&mut pointer, &mut aim, &mut commands);
            }
        } else {
            cancel_drag(&mut pointer, &mut aim);
        }
    }
}

fn present_ui(
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&GameCamera, &Camera, &GlobalTransform)>,
    aim: Res<AimState>,
    practice: Res<Practice>,
    boundary: Res<BoundaryMode>,
    tuning: Res<PhysicsTuning>,
    sweep: Res<SweepInput>,
    preset: Res<SelectedPreset>,
    pointer: Res<PointerState>,
    mut labels: Query<(&UiLabel, &mut Text, &mut TextColor)>,
    mut regions: Query<(&Region, &mut Node)>,
    mut buttons: Query<(&UiAction, &Interaction, &mut BackgroundColor)>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    for (label, mut value, mut text_color) in &mut labels {
        text_color.0 = if matches!(label, UiLabel::Action(UiAction::Sweep))
            && practice.in_flight
            && practice.sweep_allowed
        {
            NAVY
        } else {
            INK
        };
        let next = match label {
            UiLabel::Action(action) => match action {
                UiAction::View => if aim.view == ViewMode::House {
                    "Deliver"
                } else {
                    "House"
                }
                .into(),
                UiAction::Curl => if aim.clockwise { "Curl CW" } else { "Curl CCW" }.into(),
                UiAction::Color => if aim.color == StoneColor::Red {
                    "Red"
                } else {
                    "Yellow"
                }
                .into(),
                UiAction::Sweep => if practice.in_flight && !practice.sweep_allowed {
                    "Contact"
                } else {
                    "SWEEP"
                }
                .into(),
                UiAction::Place => if pointer.placing {
                    "Done placing"
                } else {
                    "Place rocks"
                }
                .into(),
                UiAction::Preset => format!("{:?} setup", preset.0),
                UiAction::Boundary => if *boundary == BoundaryMode::Remove {
                    "Remove out"
                } else {
                    "Bumpers"
                }
                .into(),
                _ => continue,
            },
            UiLabel::Status => format!(
                "PRACTICE  /  {} SHOTS  /  {}",
                practice.shot_count,
                if practice.in_flight {
                    "STONES MOVING"
                } else if aim.view == ViewMode::House {
                    "HOUSE VIEW"
                } else {
                    "DELIVERY VIEW"
                }
            ),
            UiLabel::Hint => if practice.in_flight {
                if practice.sweep_allowed {
                    "Hold SWEEP or Space for longer, straighter shots."
                } else {
                    "Stone contact - sweeping finished. Waiting for rest."
                }
            } else if pointer.placing && aim.view == ViewMode::House {
                "Choose a color. Tap empty ice or drag, then release to place."
            } else if practice.delivery_blocked {
                "Hack blocked by a short shot. Undo or Clear to deliver."
            } else if aim.tuning_open {
                "Tune between shots. Reset restores default ice."
            } else if aim.view == ViewMode::House {
                "Tap the ice to set your broom. Then Deliver."
            } else {
                "Pull back. Move sideways to aim. Release to shoot."
            }
            .into(),
            UiLabel::Power => {
                if aim.dragging {
                    format!(
                        "POWER  {:02}%   /   Release to shoot",
                        (aim.power * 100.0).round() as u32
                    )
                } else if practice.in_flight {
                    if sweep.held {
                        "SWEEPING  /  Longer and straighter".into()
                    } else {
                        "Watch the shot  /  Hold SWEEP".into()
                    }
                } else if pointer.placing && aim.view == ViewMode::House {
                    "PLACE ROCKS  /  TAP EMPTY ICE".into()
                } else if practice.delivery_blocked {
                    "HACK BLOCKED  /  Undo or Clear".into()
                } else if aim.view == ViewMode::House {
                    "SET YOUR BROOM  /  DELIVER".into()
                } else {
                    "PULL BACK THE STONE TO SHOOT".into()
                }
            }
            UiLabel::Drag => format!("Ice drag  {:.2}", tuning.drag),
            UiLabel::Curl => format!("Curl  {:.3}", tuning.curl),
            UiLabel::Bounce => format!("Stone bounce  {:.3}", tuning.restitution),
            UiLabel::Sweep => format!("Sweep effect  {:.0}%", tuning.sweep_effect * 100.0),
        };
        if value.0 != next {
            value.0 = next;
        }
    }
    let is_compact = compact(window);
    let badge_position = cameras
        .iter()
        .find(|(tag, camera, _)| tag.0 == ViewMode::Hack && camera.is_active)
        .and_then(|(_, camera, transform)| {
            camera
                .world_to_viewport(transform, RELEASE + aim.direction() * 4.0)
                .ok()
        });
    for (region, mut node) in &mut regions {
        match region {
            Region::Header => {
                node.height = px(if is_compact { 56.0 } else { 84.0 });
                node.padding = UiRect::axes(px(16), px(if is_compact { 5.0 } else { 8.0 }));
            }
            Region::Hint => {
                node.display = if is_compact {
                    Display::None
                } else {
                    Display::Flex
                }
            }
            Region::Bottom => node.height = px(if is_compact { 176.0 } else { 236.0 }),
            Region::BottomStatus => {
                node.display = if is_compact {
                    Display::None
                } else {
                    Display::Flex
                }
            }
            Region::Tuning => {
                node.display = if aim.tuning_open {
                    Display::Flex
                } else {
                    Display::None
                };
                node.top = px(if is_compact { 8.0 } else { 100.0 });
            }
            Region::PowerBadge => {
                node.display = if aim.dragging && aim.view == ViewMode::Hack {
                    Display::Flex
                } else {
                    Display::None
                };
                if let Some(position) = badge_position {
                    let (top, bottom) = if is_compact {
                        (56.0, 176.0)
                    } else {
                        (84.0, 236.0)
                    };
                    let available = (window.height() - top - bottom).max(1.0);
                    let height = (available - 12.0).clamp(1.0, 94.0);
                    node.height = px(height);
                    node.left =
                        px((position.x + 18.0).clamp(0.0, (window.width() - 14.0).max(0.0)));
                    node.top = px((position.y - height / 2.0)
                        .clamp(top + 6.0, top + (available - height - 6.0).max(6.0)));
                }
            }
            Region::PowerFill => node.height = percent(aim.power * 100.0),
        }
    }
    for (action, interaction, mut color) in &mut buttons {
        let disabled = locked(*action, &practice)
            || (*action == UiAction::Sweep && (!practice.in_flight || !practice.sweep_allowed));
        let base = match action {
            UiAction::Sweep if !disabled => CYAN,
            UiAction::Color if aim.color == StoneColor::Red => Color::srgb(0.62, 0.16, 0.24),
            UiAction::Color => Color::srgb(0.50, 0.35, 0.03),
            UiAction::Place if pointer.placing => Color::srgb(0.09, 0.39, 0.46),
            UiAction::View => Color::srgb(0.09, 0.39, 0.46),
            _ => BUTTON,
        };
        color.0 = if disabled {
            PANEL
        } else if *interaction == Interaction::Pressed {
            Color::srgb(0.2, 0.52, 0.61)
        } else if *interaction == Interaction::Hovered {
            Color::srgb(0.15, 0.29, 0.38)
        } else {
            base
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placement_release_uses_selected_color_and_can_be_canceled() {
        let mut app = App::new();
        app.add_plugins(GameModelPlugin)
            .init_resource::<PointerState>()
            .add_systems(
                Update,
                |mut pointer: ResMut<PointerState>,
                 mut aim: ResMut<AimState>,
                 mut commands: MessageWriter<GameCommand>| {
                    finish_drag(&mut pointer, &mut aim, &mut commands);
                },
            );
        let position = Vec3::new(0.5, 0.0, TEE_Z);
        let drag = ActiveDrag {
            id: PointerId::Mouse,
            origin: Vec2::ZERO,
            current: Vec2::ZERO,
            viewport: Vec2::new(400.0, 800.0),
            kind: DragKind::Place(Some(position)),
        };
        app.world_mut().resource_mut::<AimState>().color = StoneColor::Yellow;
        app.world_mut().resource_mut::<PointerState>().active = Some(drag);
        let mut cursor = bevy::ecs::message::MessageCursor::<GameCommand>::default();
        app.update();
        let messages = app.world().resource::<Messages<GameCommand>>();
        let placed: Vec<_> = cursor.read(messages).copied().collect();
        assert!(
            matches!(placed.as_slice(), [GameCommand::PlaceStone { position: p, color: StoneColor::Yellow }] if *p == position)
        );
        assert!(!app.world().resource::<AimState>().dragging);
        let mut pointer = PointerState {
            active: Some(drag),
            ..default()
        };
        let mut aim = AimState::default();
        cancel_drag(&mut pointer, &mut aim);
        assert!(pointer.active.is_none());
        app.world_mut().resource_mut::<PointerState>().active = Some(ActiveDrag {
            kind: DragKind::Place(None),
            ..drag
        });
        app.update();
        assert_eq!(
            cursor
                .read(app.world().resource::<Messages<GameCommand>>())
                .count(),
            0
        );
    }

    #[test]
    fn captured_delivery_does_not_operate_footer_buttons() {
        let mut app = App::new();
        app.add_plugins(GameModelPlugin)
            .init_resource::<SelectedPreset>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Touches>()
            .init_resource::<Time<Real>>()
            .insert_resource(PointerState {
                active: Some(ActiveDrag {
                    id: PointerId::Mouse,
                    origin: Vec2::new(200.0, 300.0),
                    current: Vec2::new(200.0, 650.0),
                    viewport: Vec2::new(400.0, 800.0),
                    kind: DragKind::Delivery,
                }),
                ..default()
            })
            .add_systems(Update, ui_actions);
        app.world_mut().spawn((
            Window {
                focused: true,
                ..default()
            },
            PrimaryWindow,
        ));
        for action in [
            UiAction::View,
            UiAction::Curl,
            UiAction::Color,
            UiAction::Cancel,
        ] {
            app.world_mut()
                .spawn((Button, action, Interaction::Pressed));
        }
        {
            let mut aim = app.world_mut().resource_mut::<AimState>();
            aim.view = ViewMode::Hack;
            aim.dragging = true;
            aim.power = 0.8;
        }
        app.update();
        let aim = app.world().resource::<AimState>();
        assert_eq!(aim.view, ViewMode::Hack);
        assert_eq!(aim.color, StoneColor::Red);
        assert!(aim.clockwise && aim.dragging);
        assert_eq!(aim.power, 0.8);
    }
    #[test]
    fn hud_constructs_with_touch_sized_buttons() {
        let mut app = App::new();
        app.add_systems(Startup, setup_ui);
        app.update();
        let mut buttons = app.world_mut().query_filtered::<&Node, With<Button>>();
        let mut count = 0;
        for node in buttons.iter(app.world()) {
            assert!(matches!(node.min_width, Val::Px(width) if width >= 48.0));
            assert!(matches!(node.height, Val::Px(height) if height >= 48.0));
            count += 1;
        }
        assert!(count > 0);
    }
    #[test]
    fn power_and_aim_are_independent() {
        let origin = Vec2::new(200.0, 300.0);
        let size = Vec2::new(400.0, 800.0);
        let (power, yaw) = map_pull(origin, origin + Vec2::new(100.0, 120.0), size);
        assert!((power - 0.5).abs() < 1e-6);
        assert!((yaw - MAX_AIM_ANGLE / 2.0).abs() < 1e-6);
        assert_eq!(
            map_pull(origin, origin + Vec2::new(0.0, 120.0), size).0,
            power
        );
        assert_eq!(
            map_pull(origin, origin + Vec2::new(100.0, 220.0), size).1,
            yaw
        );
    }
    #[test]
    fn full_power_is_reachable_before_the_bottom_edge_on_wide_screens() {
        for (size, origin) in [
            (Vec2::new(1100.0, 720.0), Vec2::new(550.0, 350.0)),
            (Vec2::new(844.0, 390.0), Vec2::new(422.0, 160.0)),
            (Vec2::new(568.0, 320.0), Vec2::new(284.0, 140.0)),
        ] {
            let end = Vec2::new(origin.x, size.y - PULL_BOTTOM_MARGIN);
            assert!((map_pull(origin, end, size).0 - 1.0).abs() < 1e-6);
            let halfway = origin.lerp(end, 0.5);
            assert!((map_pull(origin, halfway, size).0 - 0.5).abs() < 1e-6);
            let sideways = end + Vec2::new(70.0, 0.0);
            assert_eq!(
                map_pull(origin, sideways, size).0,
                map_pull(origin, end, size).0
            );
        }
    }
    #[test]
    fn portrait_power_mapping_preserves_its_existing_pull_length() {
        for (size, origin) in [
            (Vec2::new(375.0, 667.0), Vec2::new(187.5, 280.0)),
            (Vec2::new(430.0, 900.0), Vec2::new(215.0, 420.0)),
        ] {
            let distance = size.min_element() * 0.6;
            let (power, yaw) = map_pull(origin, origin + Vec2::new(36.0, 120.0), size);
            assert!((power - 120.0 / distance).abs() < 1e-6);
            assert!((yaw - 36.0 / (size.x * 0.5) * MAX_AIM_ANGLE).abs() < 1e-6);
            assert!((map_pull(origin, origin + Vec2::Y * distance, size).0 - 1.0).abs() < 1e-6);
        }
    }
    #[test]
    fn pull_is_normalized_clamped_and_cancelable() {
        let size = Vec2::new(400.0, 800.0);
        let delta = Vec2::new(-80.0, 120.0);
        assert_eq!(
            map_pull(Vec2::ZERO, delta, size),
            map_pull(Vec2::ZERO, delta * 2.0, size * 2.0)
        );
        assert_eq!(map_pull(Vec2::ZERO, Vec2::new(4.0, 5.0), size), (0.0, 0.0));
        assert_eq!(
            map_pull(Vec2::ZERO, Vec2::new(1000.0, 1000.0), size),
            (1.0, MAX_AIM_ANGLE)
        );
        assert_eq!(map_pull(Vec2::ZERO, Vec2::new(0.0, -100.0), size).0, 0.0);
    }
}
