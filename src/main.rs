use bevy::{
    prelude::*,
    time::TimeSystems,
    window::{WindowFocused, WindowResolution},
};
use ecurl::{
    controls::CurlingControlsPlugin, model::*, physics::CurlingPhysicsPlugin,
    scene::CurlingScenePlugin,
};
use std::time::Duration;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = ecurlCheckGpu)]
    fn check_gpu() -> js_sys::Promise;
    #[wasm_bindgen(js_namespace = window, js_name = ecurlReady)]
    fn browser_ready();
    #[wasm_bindgen(js_namespace = window, js_name = ecurlFailure)]
    fn browser_failure(message: &str);
    #[wasm_bindgen(js_namespace = window, js_name = ecurlDebugEnabled)]
    fn browser_debug_enabled() -> bool;
    #[wasm_bindgen(js_namespace = window, js_name = ecurlState)]
    fn browser_state(state: &str);
}

fn main() {
    #[cfg(not(target_arch = "wasm32"))]
    run();
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async {
        match wasm_bindgen_futures::JsFuture::from(check_gpu()).await {
            Ok(_) => run(),
            Err(error) => browser_failure(&error.as_string().unwrap_or_else(|| {
                "WebGPU could not start. Please reload or try another browser.".into()
            })),
        }
    });
}

fn run() {
    let window = Window {
        title: "ECURL — Curling playground".into(),
        resolution: WindowResolution::new(430, 900),
        canvas: Some("#game".into()),
        fit_canvas_to_parent: true,
        // CSS and the DOM shell prevent gestures only when an event is cancelable.
        prevent_default_event_handling: false,
        ..default()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let window = {
        let mut desktop_window = window;
        if std::env::args().any(|arg| arg == "--landscape") {
            desktop_window.resolution = WindowResolution::new(1100, 720);
        }
        desktop_window
    };
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb(0.025, 0.045, 0.075)))
        .insert_resource(Time::<Virtual>::from_max_delta(Duration::from_millis(50)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(window),
            ..default()
        }))
        .add_plugins((
            GameModelPlugin,
            CurlingPhysicsPlugin,
            CurlingScenePlugin,
            CurlingControlsPlugin,
        ))
        .add_systems(First, pause_when_unfocused.before(TimeSystems));
    #[cfg(target_arch = "wasm32")]
    {
        use bevy::render::error_handler::{RenderErrorHandler, RenderErrorPolicy};

        app.insert_resource(RenderErrorHandler(|_, world, _| {
            browser_failure(
                "WebGPU rendering stopped. Reload the game or try another browser or graphics device.",
            );
            world.write_message(bevy::app::AppExit::error());
            RenderErrorPolicy::StopRendering
        }));
        let previous_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            browser_failure(
                "The game stopped unexpectedly. Reload to restart, or try another WebGPU browser.",
            );
            previous_hook(info);
        }));
        app.add_systems(Update, signal_browser_ready);
        if browser_debug_enabled() {
            app.add_systems(
                PostUpdate,
                inspect_browser_state.after(bevy::transform::TransformSystems::Propagate),
            );
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    configure_capture(&mut app);
    app.run();
}

fn pause_when_unfocused(
    mut focus: MessageReader<WindowFocused>,
    mut clock: ResMut<Time<Virtual>>,
    mut aim: ResMut<AimState>,
    mut sweep: ResMut<SweepInput>,
) {
    for event in focus.read() {
        if event.focused {
            clock.unpause();
        } else {
            clock.pause();
            aim.dragging = false;
            aim.power = 0.0;
            sweep.held = false;
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn signal_browser_ready(mut frames: Local<u32>) {
    *frames += 1;
    if *frames == 5 {
        browser_ready();
    }
}

/// Read-only inspection is opt-in via ?debug=1, for browser integration checks.
#[cfg(target_arch = "wasm32")]
fn inspect_browser_state(
    aim: Res<AimState>,
    practice: Res<Practice>,
    sweep: Res<SweepInput>,
    cameras: Query<(&Camera, &GlobalTransform), With<ecurl::scene::GameCamera>>,
) {
    let release = cameras
        .iter()
        .find(|(camera, _)| camera.is_active)
        .and_then(|(camera, transform)| camera.world_to_viewport(transform, RELEASE).ok())
        .unwrap_or_default();
    browser_state(&format!(
        "{{\"view\":\"{:?}\",\"dragging\":{},\"power\":{},\"shots\":{},\"in_flight\":{},\"sweeping\":{},\"blocked\":{},\"tuning_open\":{},\"release\":[{},{}]}}",
        aim.view,
        aim.dragging,
        aim.power,
        practice.shot_count,
        practice.in_flight,
        sweep.held,
        practice.delivery_blocked,
        aim.tuning_open,
        release.x,
        release.y,
    ));
}

/// A real rendered frame for desktop smoke checks, without platform screenshot tools.
#[cfg(not(target_arch = "wasm32"))]
fn configure_capture(app: &mut App) {
    use bevy::{
        app::AppExit,
        render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
    };
    let args: Vec<String> = std::env::args().collect();
    let hack_view = args.iter().any(|arg| arg == "--hack-view");
    let flight_capture = args.iter().any(|arg| arg == "--capture-flight");
    if hack_view || flight_capture {
        app.world_mut().resource_mut::<AimState>().view = ViewMode::Hack;
    }
    if args.iter().any(|arg| arg == "--tuning-open") {
        app.world_mut().resource_mut::<AimState>().tuning_open = true;
    }
    let Some(index) = args.iter().position(|arg| arg == "--capture-frame") else {
        return;
    };
    let Some(path) = args.get(index + 1).cloned() else {
        panic!("--capture-frame requires a PNG path");
    };
    if flight_capture {
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_secs_f64(1.0 / 60.0),
        ));
    }
    app.add_systems(
        Update,
        (move |mut commands: Commands,
               mut frames: Local<u32>,
               mut aim: ResMut<AimState>,
               mut clock: ResMut<Time<Virtual>>,
               mut shots: MessageWriter<GameCommand>| {
            *frames += 1;
            if flight_capture {
                clock.unpause();
                if *frames == 30 {
                    shots.write(GameCommand::Launch(ShotCommand {
                        direction: Vec3::Z,
                        speed: MAX_SHOT_SPEED,
                        spin: -0.8,
                        color: StoneColor::Red,
                    }));
                }
            } else if hack_view {
                // Keep the preview visible even if a capture window starts unfocused.
                aim.dragging = true;
                aim.power = 0.5;
            }
            if *frames == 180 {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(path.clone()))
                    .observe(
                        |_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| {
                            exit.write(AppExit::Success);
                        },
                    );
            }
            if *frames == 1200 {
                panic!("Timed out waiting for screenshot capture");
            }
        })
        .after(GameSet::Input)
        .before(GameSet::Commands),
    );
}
