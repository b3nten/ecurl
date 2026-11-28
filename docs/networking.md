# Networking foundation — checkpoint 1

## Scope and status

The opt-in `networking` feature adds a plumbing proof, **not networked curling yet**. The default `ecurl` game remains the existing local practice app.

The proof uses Lightyear **0.30.1** with separate Bevy Apps/Worlds for server and client. Only the server advances a scalar test position at 120 Hz. Lightyear replicates it at 20 Hz and interpolates the received history on the client. A reliable ordered request/reply verifies traffic in both directions. No prediction, rollback, lockstep, authentication, lobby, match rules, or reconnect policy is implemented.

Native tests cover request/reply, interpolated visual updates, receive-side latency at both endpoints, complete loss, two independent sessions, and an actual loopback WebSocket connection. Native/wasm compilation and a Trunk browser build are checked separately. These are not a mobile browser compatibility test or a hosting-capacity benchmark.

`lightyear_avian3d` is not needed for this scalar proof and is not enabled yet. Avian remains unchanged. Its integration and custom ice behavior belong to the gameplay migration, not this harness.

## Run locally

```sh
cargo run --no-default-features --features networking --bin ecurl-net-probe -- --local --seconds 10
```

Add symmetric inbound impairment:

```sh
cargo run --no-default-features --features networking --bin ecurl-net-probe --   --local --latency-ms 40 --jitter-ms 8 --loss 0.02 --seconds 10
```

Each endpoint receives 40 ms base delay, approximately **80 ms added RTT**, plus jitter and frame scheduling. `--loss` is a probability, not a percentage. `--seconds 0` runs indefinitely. Client/local runs return a nonzero exit code if they finish without receiving both the reply and replicated motion. Settings are validated; probabilities must be finite and in 0–1, and delay/jitter are capped at 60 seconds.

## Run through real sockets

Terminal 1:

```sh
cargo run --no-default-features --features networking --bin ecurl-net-probe --   --server 127.0.0.1:9000 --latency-ms 40
```

Terminal 2:

```sh
cargo run --no-default-features --features networking --bin ecurl-net-probe --   --connect ws://127.0.0.1:9000 --latency-ms 40 --seconds 10
```

Remote mode configures **only the endpoint you start**. Set server and client impairments separately to test asymmetric links. The listener is development-only: plain WebSocket, no TLS or authentication. Do not expose it publicly. A secure deployment would need trusted TLS (for example a reverse proxy providing `wss://`) and an admission policy. Native clients validate wss certificates using system roots; certificate validation is not disabled.

## Browser diagnostic

```sh
trunk serve net-probe.html --dist target/net-probe-web
```

Open <http://localhost:8080>. This uses a separate Trunk target and output directory, leaving the regular game's `dist/` alone. The page displays connection status, reply count, interpolation synchronization and a moving marker; it needs no WebGPU.

- `local` starts separate client/server worlds inside wasm, linked through the same serialized protocol.
- `ws://127.0.0.1:9000` connects to the headless development listener.
- Use the form to set latency, jitter, and loss, then restart the probe.
- The marker wraps visually every 10 position units; this is a display loop, not a simulation reset.
- An HTTPS page generally requires `wss://`, not plain `ws://`. On a phone, localhost refers to the phone, not the development computer. Use a reachable host and valid TLS for device testing.

The page exposes `window.probeState` for automated/manual inspection. Real browser runtime and iPhone/Android behavior still require validation; a successful wasm build alone does not establish either.

## Network impairment limitations

Conditioning runs on Lightyear's inbound packet buffers, above the underlying transport. Both the Crossbeam local transport and WebSocket use the same protocol and conditioning boundary.

WebSocket is a compatibility-first proof transport, **not a final transport decision**. It uses reliable ordered TCP. Synthetic dropped Lightyear packets test our upper-layer delivery behavior but do not reproduce TCP retransmission stalls, congestion, or all real-world mobile network conditions. Jitter may also reorder buffered payloads. WebTransport/datagrams and OS-level impairment should be evaluated when selecting the gameplay transport.

Local transport still serializes requests and replicated state; it never shares gameplay components or permits the client to mutate the server world. It does not pretend to have physical network overhead.

## Layout

- `src/network_probe.rs`: shared protocol, separate client/server plugins, local and WebSocket setup, impairment settings.
- `src/network_probe_tests.rs`: isolated-world and loopback integration tests.
- `src/bin/net_probe.rs`: standalone native CLI / browser entry point.
- `net-probe.html`: renderer-independent browser diagnostic.

The separate-session test proves independent worlds, not a shared-listener multi-match router. Hosting many match worlds behind one listener still needs design and validation. No 100-game performance or monthly cost claim has been established.

## Verify

```sh
cargo test --no-default-features --features networking --lib
cargo test --features networking --lib
cargo check --features networking --all-targets
cargo check --no-default-features --features networking --target wasm32-unknown-unknown --bin ecurl-net-probe
cargo check --target wasm32-unknown-unknown --bin ecurl
trunk build net-probe.html --dist target/net-probe-web
```

## Next checkpoint

Move the practice command/tuning/sweeping authority boundary onto defined server ticks, then replicate curling state to a presentation-only client. Keep camera and unfinished aim gestures local. Explicitly handle interpolation discontinuities for undo/reset. Do not add matchmaking, clocks, rankings, reconnect grace periods or prediction in that migration.
