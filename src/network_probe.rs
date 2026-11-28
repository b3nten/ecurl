//! Isolated networking proof, not yet connected to curling gameplay.
//! The client has no simulation systems: its probe position is replicated/interpolated.
use bevy::prelude::*;
use lightyear::prelude::server::{ClientOf, Started};
use lightyear::prelude::*;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const TICK: Duration = Duration::from_nanos(8_333_333);

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProbePosition(pub f32);

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeRequest(pub u64);
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProbeReply(pub u64);
struct ProbeChannel;

#[derive(Resource, Default, Debug)]
pub struct ProbeStats {
    pub replies: Vec<u64>,
    pub requests_received: usize,
}

/// Each endpoint's inbound impairment; symmetric settings add twice the base delay to RTT.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct NetworkConditions {
    pub latency_ms: u64,
    pub jitter_ms: u64,
    pub loss: f32,
}
impl NetworkConditions {
    pub fn validate(self) -> Result<Self, &'static str> {
        if self.latency_ms > 60_000 || self.jitter_ms > 60_000 {
            return Err("latency and jitter must be at most 60000 ms");
        }
        if !self.loss.is_finite() || !(0.0..=1.0).contains(&self.loss) {
            return Err("loss must be a finite probability in 0..=1");
        }
        Ok(self)
    }
    fn conditioner(self) -> RecvLinkConditioner {
        let config = LinkConditionerConfig::default()
            .with_incoming_latency(Duration::from_millis(self.latency_ms))
            .with_incoming_jitter(Duration::from_millis(self.jitter_ms))
            .with_fixed_loss(self.loss);
        RecvLinkConditioner::new(config)
    }
    fn link(self) -> Link {
        Link::default().with_conditioner(self.conditioner())
    }
}

struct ProbeProtocol;
impl Plugin for ProbeProtocol {
    fn build(&self, app: &mut App) {
        app.add_channel::<ProbeChannel>(ChannelSettings {
            mode: ChannelMode::OrderedReliable(ReliableSettings::default()),
            ..default()
        })
        .add_direction(NetworkDirection::Bidirectional);
        app.register_message::<ProbeRequest>()
            .add_direction(NetworkDirection::ClientToServer);
        app.register_message::<ProbeReply>()
            .add_direction(NetworkDirection::ServerToClient);
        app.component::<ProbePosition>().replicate();
        app.interpolate_with::<ProbePosition>(InterpolationFns::interpolate(|a, b, t| {
            ProbePosition(a.0 + (b.0 - a.0) * t)
        }));
    }
}

pub struct ProbeServerPlugin(pub NetworkConditions);
impl Plugin for ProbeServerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(self.0.validate().expect("invalid network conditions"))
            .init_resource::<ProbeStats>()
            .add_plugins(server::ServerPlugins {
                tick_duration: TICK,
            })
            .add_plugins(ProbeProtocol)
            .insert_resource(ReplicationMetadata::new(Duration::from_millis(50)))
            .add_observer(configure_server_link)
            .add_systems(Startup, spawn_probe)
            .add_systems(FixedUpdate, move_probe)
            .add_systems(Update, reply_to_requests);
    }
}

pub struct ProbeClientPlugin;
impl Plugin for ProbeClientPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProbeStats>()
            .add_plugins(client::ClientPlugins {
                tick_duration: TICK,
            })
            .add_plugins(ProbeProtocol)
            .add_systems(Update, (send_request, receive_replies));
    }
}

fn configure_server_link(event: On<Add, LinkOf>, mut commands: Commands) {
    commands.entity(event.entity).insert(ReplicationSender);
}
fn spawn_probe(mut commands: Commands) {
    commands.spawn((
        ProbePosition(0.0),
        Replicate::to_clients(NetworkTarget::All),
        InterpolationTarget::to_clients(NetworkTarget::All),
    ));
}
fn move_probe(time: Res<Time<Fixed>>, mut positions: Query<&mut ProbePosition>) {
    for mut position in &mut positions {
        position.0 += time.delta_secs();
    }
}
fn reply_to_requests(
    mut links: Query<
        (
            &mut MessageReceiver<ProbeRequest>,
            &mut MessageSender<ProbeReply>,
        ),
        With<ClientOf>,
    >,
    mut stats: ResMut<ProbeStats>,
) {
    for (mut receiver, mut sender) in &mut links {
        for request in receiver.receive() {
            stats.requests_received += 1;
            sender.send::<ProbeChannel>(ProbeReply(request.0));
        }
    }
}
#[derive(Component)]
struct RequestSent;
fn send_request(
    mut links: Query<
        (Entity, &mut MessageSender<ProbeRequest>),
        (With<Client>, With<Connected>, Without<RequestSent>),
    >,
    mut commands: Commands,
) {
    for (entity, mut sender) in &mut links {
        sender.send::<ProbeChannel>(ProbeRequest(42));
        commands.entity(entity).insert(RequestSent);
    }
}
fn receive_replies(
    mut links: Query<&mut MessageReceiver<ProbeReply>>,
    mut stats: ResMut<ProbeStats>,
) {
    for mut receiver in &mut links {
        for reply in receiver.receive() {
            stats.replies.push(reply.0);
        }
    }
}

/// Separate Apps/Worlds joined only by serialized Lightyear traffic.
/// Call after adding the corresponding probe plugins and before updating the apps.
pub fn connect_local(
    server: &mut App,
    client: &mut App,
    conditions: NetworkConditions,
) -> (Entity, Entity) {
    let (client_io, server_io) = lightyear::crossbeam::CrossbeamIo::new_pair();
    let server_conditions = *server.world().resource::<NetworkConditions>();
    let server_entity = server
        .world_mut()
        .spawn((
            server::RawServer,
            Server::new(Some(server_conditions.conditioner())),
        ))
        .id();
    server.world_mut().entity_mut(server_entity).insert(Started);
    let mirror = server
        .world_mut()
        .spawn((
            LinkOf {
                server: server_entity,
            },
            server_io,
        ))
        .id();
    server.world_mut().trigger(LinkStart { entity: mirror });
    let client_entity = client
        .world_mut()
        .spawn((
            client::RawClient,
            client_io,
            conditions
                .validate()
                .expect("invalid network conditions")
                .link(),
            ReplicationReceiver,
        ))
        .id();
    client.world_mut().trigger(Connect {
        entity: client_entity,
    });
    (mirror, client_entity)
}

pub fn headless_server(conditions: NetworkConditions) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins.set(bevy::app::ScheduleRunnerPlugin::run_loop(
            Duration::from_millis(4),
        )),
        bevy::state::app::StatesPlugin,
    ))
    .add_plugins(ProbeServerPlugin(conditions));
    app
}
pub fn headless_client() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins.set(bevy::app::ScheduleRunnerPlugin::run_loop(
            Duration::from_millis(4),
        )),
        bevy::state::app::StatesPlugin,
    ))
    .add_plugins(ProbeClientPlugin);
    app
}

/// Development-only unencrypted listener. Use a TLS proxy for remote deployment.
#[cfg(not(target_arch = "wasm32"))]
pub fn listen_websocket(app: &mut App, address: std::net::SocketAddr) -> Entity {
    let conditions = *app.world().resource::<NetworkConditions>();
    let config = server::ServerConfig::builder()
        .with_bind_address(address)
        .with_no_encryption();
    let entity = app
        .world_mut()
        .spawn((
            server::RawServer,
            LocalAddr(address),
            server::WebSocketServerIo { config },
            Server::new(Some(conditions.conditioner())),
        ))
        .id();
    app.world_mut().trigger(server::Start { entity });
    entity
}

/// Native wss uses system roots; browser certificate validation is controlled by the browser.
pub fn connect_websocket(
    app: &mut App,
    url: &str,
    conditions: NetworkConditions,
) -> Result<Entity, &'static str> {
    if !url.starts_with("ws://") && !url.starts_with("wss://") {
        return Err("expected a ws:// or wss:// URL");
    }
    let conditions = conditions.validate()?;
    #[cfg(not(target_arch = "wasm32"))]
    let config = if url.starts_with("ws://") {
        client::ClientConfig::builder().with_no_encryption()
    } else {
        client::ClientConfig::default()
    };
    #[cfg(target_arch = "wasm32")]
    let config = client::ClientConfig::default();
    let entity = app
        .world_mut()
        .spawn((
            client::RawClient,
            // RawClient needs LocalAddr when Linked fires. Browser WebSockets expose no
            // local address, and native Aeronet may publish it after Session/Linked.
            // This is only a local connection identifier, never authentication.
            LocalAddr("127.0.0.1:0".parse().unwrap()),
            client::WebSocketClientIo::from_url(config, url),
            conditions.link(),
            ReplicationReceiver,
        ))
        .id();
    app.world_mut().trigger(Connect { entity });
    Ok(entity)
}

#[cfg(test)]
#[path = "network_probe_tests.rs"]
mod tests;
