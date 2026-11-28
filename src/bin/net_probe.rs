//! Networking plumbing proof, independent of the curling app and its renderer.
use bevy::prelude::*;
use ecurl::network_probe::*;
use lightyear::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    if let Err(error) = native() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn native() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut mode = None;
    let mut conditions = NetworkConditions::default();
    let mut seconds = None;
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} requires a value"));
        match arg.as_str() {
            "--help" => {
                println!(
                    "ecurl-net-probe [--local | --server 127.0.0.1:9000 | --connect ws://127.0.0.1:9000] [--latency-ms 40] [--jitter-ms 8] [--loss 0.02] [--seconds 10]\nImpairments are inbound/one-way; --local configures both endpoints. Server runs until stopped unless --seconds is set. --seconds 0 runs indefinitely."
                );
                return Ok(());
            }
            "--local" | "--server" | "--connect" => {
                if mode.is_some() {
                    return Err("choose only one mode".into());
                }
                let destination = if arg == "--local" {
                    String::new()
                } else {
                    value()?
                };
                mode = Some((arg, destination));
            }
            "--latency-ms" => {
                conditions.latency_ms = value()?.parse().map_err(|_| "invalid latency")?
            }
            "--jitter-ms" => {
                conditions.jitter_ms = value()?.parse().map_err(|_| "invalid jitter")?
            }
            "--loss" => conditions.loss = value()?.parse().map_err(|_| "invalid loss")?,
            "--seconds" => seconds = Some(value()?.parse::<u64>().map_err(|_| "invalid seconds")?),
            _ => return Err(format!("unknown option: {arg}")),
        }
    }
    let conditions = conditions.validate()?;
    let (mode, destination) = mode.unwrap_or_else(|| ("--local".into(), String::new()));
    let is_server = mode == "--server";
    let seconds = seconds.unwrap_or(if is_server { 0 } else { 10 });
    let mut server = if mode != "--connect" {
        Some(headless_server(conditions))
    } else {
        None
    };
    let mut client = if is_server {
        None
    } else {
        Some(headless_client())
    };
    if is_server {
        listen_websocket(
            server.as_mut().unwrap(),
            destination.parse().map_err(|_| "invalid bind address")?,
        );
        println!("starting development ws listener at {destination} (no TLS or authentication)");
    } else if mode == "--connect" {
        connect_websocket(client.as_mut().unwrap(), &destination, conditions)?;
    } else {
        connect_local(
            server.as_mut().unwrap(),
            client.as_mut().unwrap(),
            conditions,
        );
    }
    for app in server.iter_mut().chain(client.iter_mut()) {
        app.finish();
        app.cleanup();
    }
    let start = std::time::Instant::now();
    let mut next_report = Duration::ZERO;
    loop {
        if let Some(app) = &mut server {
            app.update();
        }
        if let Some(app) = &mut client {
            app.update();
        }
        if start.elapsed() >= next_report {
            if let Some(app) = &mut client {
                let connected = app
                    .world_mut()
                    .query_filtered::<Entity, With<Connected>>()
                    .iter(app.world())
                    .count();
                let position = app
                    .world_mut()
                    .query::<&ProbePosition>()
                    .iter(app.world())
                    .next()
                    .map(|p| p.0);
                println!(
                    "connected={connected} replies={:?} interpolated_position={position:?}",
                    app.world().resource::<ProbeStats>().replies
                );
            } else if let Some(app) = &server {
                println!(
                    "requests_received={}",
                    app.world().resource::<ProbeStats>().requests_received
                );
            }
            next_report += Duration::from_secs(1);
        }
        if seconds > 0 && start.elapsed() >= Duration::from_secs(seconds) {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    if let Some(app) = &mut client {
        let has_motion = app
            .world_mut()
            .query::<&ProbePosition>()
            .iter(app.world())
            .any(|p| p.0 > 0.0);
        if app.world().resource::<ProbeStats>().replies != [42] || !has_motion {
            return Err(
                "probe did not receive both reply and replicated motion before timeout".into(),
            );
        }
    }
    Ok(())
}

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window, js_name = probeTarget)]
    fn target() -> String;
    #[wasm_bindgen(js_namespace = window, js_name = probeConditions)]
    fn conditions() -> String;
    #[wasm_bindgen(js_namespace = window, js_name = probeReport)]
    fn report(connected: bool, replies: u32, position: f32, synced: bool);
}
#[cfg(target_arch = "wasm32")]
struct LocalServer(App);
#[cfg(target_arch = "wasm32")]
fn main() {
    let values = conditions();
    let values: Vec<&str> = values.split(',').collect();
    let conditions = NetworkConditions {
        latency_ms: values[0].parse().expect("invalid latency"),
        jitter_ms: values[1].parse().expect("invalid jitter"),
        loss: values[2].parse().expect("invalid loss"),
    }
    .validate()
    .expect("invalid conditions");
    let mut client = headless_client();
    let url = target();
    if url == "local" {
        let mut server = headless_server(conditions);
        connect_local(&mut server, &mut client, conditions);
        server.finish();
        server.cleanup();
        client.insert_non_send(LocalServer(server));
        client.add_systems(First, |mut server: NonSendMut<LocalServer>| {
            server.0.update();
        });
    } else {
        connect_websocket(&mut client, &url, conditions).expect("invalid URL");
    }
    client.add_systems(
        Last,
        |connections: Query<(), With<Connected>>,
         positions: Query<&ProbePosition>,
         stats: Res<ProbeStats>,
         timeline: Res<InterpolationTimeline>| {
            report(
                !connections.is_empty(),
                stats.replies.len() as u32,
                positions.iter().next().map_or(-1.0, |p| p.0),
                timeline.is_synced(),
            );
        },
    );
    client.run();
}
