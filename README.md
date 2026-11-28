# ECURL

A portrait-first curling playground built with Bevy 0.19 and Avian 0.7. Real 3D rigid bodies handle impacts, falls and slopes; contact-dependent ice behavior supplies drag, curl and sweeping. Graphics are entirely primitives.

## Run

Native desktop:

```sh
cargo run
```

The native window starts in a phone-shaped layout. Use `cargo run -- --landscape` for a wide window.

Browser development:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --locked
trunk serve
```

Open <http://localhost:8080>. A current browser with WebGPU and a compatible graphics adapter is required. Safari on iPhone and Chrome on Android are the primary phone targets. WebGPU requires **HTTPS or localhost**; plain HTTP served from another computer on your LAN will not work on a phone.

Build static browser files:

```sh
trunk build --release
```

Serve the generated `dist/` directory through HTTPS for phone testing or hosting, with gzip or Brotli compression enabled for `.wasm` files. No JavaScript package manager, imported models, textures, or asset server is required. The loading screen reports unsupported WebGPU and startup errors. The release build uses the `wasm-release` Cargo profile and strips symbol names to reduce the download size.

## Play

1. In **House** view, tap or drag on the ice to place your broom. It is a visual aiming reference, including when placed on a target stone.
2. Press **Deliver** to move to the hack. Choose the handle color and clockwise/counterclockwise curl.
3. Press the stone and drag backward to set weight. Move sideways to adjust aim independently. The arrow always stays 12 metres long; its adjacent meter shows power. Full power fits within the space below your press, including in a wide window. The weight meter spans the upper 40% of release speed (3.6–6.0 m/s), giving finer control without increasing maximum power; returning to the press still cancels.
4. Release to shoot. Return near the original press position to cancel, press Escape on desktop, or use Cancel with a second touch.
5. Hold **SWEEP** or Space while the delivered stone slides. Sweeping carries it farther and reduces curl; its first stone collision ends sweeping for that shot.

The delivery camera follows the thrown stone down the sheet, then switches overhead at the far hog line. Switching views manually during a shot overrides that automatic switch. The next delivery becomes available after all stones settle. A very short shot can block the hack; use Undo or Clear to free it.

- **Place rocks** switches to overhead placement mode. Choose Red or Yellow, then tap empty ice or drag and release to add a stationary rock. A colored ring previews the position while held. Overlapping or off-sheet placements are ignored, and placement is disabled while stones are moving. Press **Done placing** to return to broom aiming, or **Deliver** to shoot.
- **Undo** restores the whole sheet to before the last shot or manual placement, including removed stones, and also works during travel.
- **Clear** empties the sheet. The setup button cycles through empty ice, a nose-hit target, an angled target, and a double-takeout arrangement.
- **Remove out / Bumpers** switches between normal side/back-line removal and physical perimeter rebounds.
- **Ice tuning** exposes drag, curl, stone restitution and sweep effectiveness. Adjust between shots; Reset restores defaults.

There is no aim snapping, predicted trajectory, fast-forward, scoring, turn order, or hog-line enforcement. Practice state is kept only for the current session.

## Physics and extension points

`model` defines shared commands, stable stone IDs, tuning and practice state. `physics` runs without a renderer; `scene` and `controls` are behind the default `client` Cargo feature.

- Physics runs at 120 Hz with two solver substeps and interpolated rendering.
- Stones have 20 kg mass, cylindrical colliders and unrestricted translation/rotation. Ice friction and restitution are separated from stone contacts.
- Supporting contacts apply tangent-plane drag and spin-dependent curl. Curl rotates velocity without adding kinetic energy. Airborne stones receive neither ice forces nor sweeping.
- `IceSurface` on collider geometry carries drag/curl multipliers; ramps can reuse the same behavior. The regression suite includes slopes, drops and landings.
- `GameCommand::Launch(ShotCommand)` and `SweepInput` keep simulation input independent of touch and rendering. Future multiplayer can feed the same simulation; no networking or cross-machine lockstep guarantee is implemented.

Default tuning is 0.30 ice drag, 0.09 curl, 0.999 stone bounce and 50% sweep effectiveness. Default ice produces roughly a 16-second draw (around 4.79 m/s release speed, or 50% on the weight meter) and a metre of lateral curl. Ice drag controls how quickly rocks shed speed after hits; stone bounce controls collision restitution. A nose hit transfers nearly all forward motion into its target. Tune for feel using the in-game panel.

## Networking foundation

An opt-in Lightyear client/server probe is available independently of the current practice game. It tests separate worlds, request/reply, server-owned motion, interpolation, and simulated latency/loss, with local and WebSocket transports. See [the networking guide](docs/networking.md) for native/browser commands, checks, limitations, and the next checkpoint. The normal game does not use networking yet.

## Verify

```sh
cargo test --no-default-features --lib
cargo test --lib
cargo check --all-targets
cargo check --target wasm32-unknown-unknown
```

Physics regressions cover nose and glancing impacts, full-power CCD, touching groups, curl symmetry and energy, sweeping, 3D terrain, bounds and complete undo. Client tests cover independent aim/weight, normalized pull gestures and construction of touch-sized controls.

For a native rendering smoke check, the app can capture a PNG and exit:

```sh
cargo run -- --capture-frame /tmp/ecurl-house.png
cargo run -- --hack-view --capture-frame /tmp/ecurl-hack.png
cargo run -- --landscape --capture-flight --capture-frame /tmp/ecurl-follow.png
cargo run -- --landscape --tuning-open --capture-frame /tmp/ecurl-tuning.png
```

Real-device iPhone/Android touch behavior and performance should be checked on an HTTPS deployment. Portrait, landscape, browser resizing, focus loss, touch cancellation and low frame rates are the important manual cases.
