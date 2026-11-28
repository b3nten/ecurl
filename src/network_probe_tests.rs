use super::*;
use bevy::time::TimeUpdateStrategy;
use std::thread::sleep;

fn pair(conditions: NetworkConditions) -> (App, App) {
    let mut server = headless_server(conditions);
    let mut client = headless_client();
    connect_local(&mut server, &mut client, conditions);
    server.finish();
    server.cleanup();
    client.finish();
    client.cleanup();
    (server, client)
}
fn position(app: &mut App) -> f32 {
    app.world_mut()
        .query::<&ProbePosition>()
        .single(app.world())
        .unwrap()
        .0
}

#[test]
fn separate_worlds_exchange_messages_and_interpolate_server_motion() {
    let (mut server, mut client) = pair(NetworkConditions::default());
    let frame = Duration::from_millis(10);
    server.insert_resource(TimeUpdateStrategy::ManualDuration(frame));
    client.insert_resource(TimeUpdateStrategy::ManualDuration(frame));
    let mut visual_updates = 0;
    let mut previous = None;
    for frame in 0..300 {
        server.update();
        client.update();
        if frame >= 200 {
            let current = position(&mut client);
            if previous.is_some_and(|p| current > p) {
                visual_updates += 1;
            }
            previous = Some(current);
        }
    }
    // 20 Hz snapshots cannot produce this many visual updates in one second
    // without interpolation at the client's 100 Hz frame rate.
    assert!(visual_updates > 40, "only {visual_updates} visual updates");
    assert_eq!(server.world().resource::<ProbeStats>().requests_received, 1);
    assert_eq!(client.world().resource::<ProbeStats>().replies, [42]);
    let authoritative = position(&mut server);
    let rendered = position(&mut client);
    assert!(
        authoritative > 2.0,
        "server did not advance: {authoritative}"
    );
    assert!(
        rendered > 1.0 && rendered < authoritative,
        "interpolated={rendered}, server={authoritative}"
    );
    assert!(
        client
            .world_mut()
            .query::<&Interpolated>()
            .iter(client.world())
            .count()
            == 1
    );
    assert!(
        client
            .world()
            .resource::<InterpolationTimeline>()
            .is_synced()
    );
    // Client-only updates cannot change the authoritative world.
    let before = position(&mut server);
    for _ in 0..10 {
        client.update();
    }
    assert_eq!(position(&mut server), before);
}

#[test]
fn latency_is_applied_in_both_directions() {
    let delay = Duration::from_millis(40);
    let (mut server, mut client) = pair(NetworkConditions {
        latency_ms: 40,
        ..default()
    });
    let start = std::time::Instant::now();
    while start.elapsed() < delay {
        server.update();
        client.update();
        sleep(Duration::from_millis(2));
    }
    assert!(client.world().resource::<ProbeStats>().replies.is_empty());
    while start.elapsed() < Duration::from_secs(3) {
        server.update();
        client.update();
        if !client.world().resource::<ProbeStats>().replies.is_empty() {
            break;
        }
        sleep(Duration::from_millis(2));
    }
    assert_eq!(client.world().resource::<ProbeStats>().replies, [42]);
    assert!(start.elapsed() >= delay * 2);
}

#[test]
fn complete_packet_loss_prevents_delivery() {
    let (mut server, mut client) = pair(NetworkConditions {
        loss: 1.0,
        ..default()
    });
    for _ in 0..100 {
        server.update();
        client.update();
    }
    assert_eq!(server.world().resource::<ProbeStats>().requests_received, 0);
    assert!(client.world().resource::<ProbeStats>().replies.is_empty());
    assert_eq!(
        client
            .world_mut()
            .query::<&ProbePosition>()
            .iter(client.world())
            .count(),
        0
    );
}

#[test]
fn independent_sessions_do_not_share_state_or_requests() {
    let (mut a, mut client_a) = pair(NetworkConditions::default());
    let (mut b, mut client_b) = pair(NetworkConditions::default());
    for _ in 0..50 {
        a.update();
        client_a.update();
    }
    assert_eq!(a.world().resource::<ProbeStats>().requests_received, 1);
    assert_eq!(b.world().resource::<ProbeStats>().requests_received, 0);
    for _ in 0..50 {
        b.update();
        client_b.update();
    }
    assert_eq!(b.world().resource::<ProbeStats>().requests_received, 1);
    assert_eq!(client_a.world().resource::<ProbeStats>().replies, [42]);
    assert_eq!(client_b.world().resource::<ProbeStats>().replies, [42]);
}

#[test]
fn impairment_settings_are_validated() {
    assert!(
        NetworkConditions {
            loss: f32::NAN,
            ..default()
        }
        .validate()
        .is_err()
    );
    assert!(
        NetworkConditions {
            loss: 1.1,
            ..default()
        }
        .validate()
        .is_err()
    );
    assert!(
        NetworkConditions {
            latency_ms: 60_001,
            ..default()
        }
        .validate()
        .is_err()
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn websocket_round_trip_and_replication() {
    let mut server = headless_server(NetworkConditions::default());
    let mut client = headless_client();
    let listener = listen_websocket(&mut server, "127.0.0.1:0".parse().unwrap());
    server.finish();
    server.cleanup();
    let started = std::time::Instant::now();
    let address = loop {
        server.update();
        let address = server.world().get::<LocalAddr>(listener).unwrap().0;
        if server.world().get::<Started>(listener).is_some() && address.port() != 0 {
            break address;
        }
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "listener did not bind"
        );
        sleep(Duration::from_millis(4));
    };
    connect_websocket(
        &mut client,
        &format!("ws://{address}"),
        NetworkConditions::default(),
    )
    .unwrap();
    client.finish();
    client.cleanup();
    let start = std::time::Instant::now();
    loop {
        server.update();
        client.update();
        let has_position = client
            .world_mut()
            .query::<&ProbePosition>()
            .iter(client.world())
            .any(|p| p.0 > 0.0);
        if has_position && client.world().resource::<ProbeStats>().replies == [42] {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "WebSocket connection failed to exchange reply and replicated state"
        );
        sleep(Duration::from_millis(4));
    }
    assert_eq!(server.world().resource::<ProbeStats>().requests_received, 1);
}
