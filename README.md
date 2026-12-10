# Stunts reverse engineering in Rust

A partial native port of the original DOS game, using Ghidra for analysis and original x86 execution to validate behavior. The project provides a reusable Rust library, an analysis CLI and **experimental GPU and software frontends**. Full original-game physics and rendering are still being reconstructed.

## Implemented

- Resource decompression validated against all 79 compressed files; directory readers for 13 plain and 71 decoded resource archives.
- Readers for all 41 tracks, the default replay, and parameters for all eleven cars.
- Reconstruction of the original DOS executables for MCGA, CGA, Tandy and EGA.
- Complete speed and grip kernels, gearbox/torque/RPM handling, steering, exact trigonometry, matrices, rotations and random state.
- Original player-physics preparation and four-wheel prediction, checked against 704 original-code cases across all eleven cars. Original terrain contact, suspension resolution and final world integration remain pending.
- Optional desktop prototype: keyboard driving, original track/terrain/scenery meshes and Indy polygons, chase camera, minimap, experimental suspension against scene triangles and swept wall collisions.
- Original slope-road substitution validated against all 65,536 byte input pairs; scene metadata extracted directly from the unchanged executable.
- Native control traces checked against 6600 sequential frames of original DOS function execution.
- Native main/pause menus with all 41 tracks and 11 cars, track preview, controls and race restart. Opening a menu freezes simulation time.
- Modern wgpu rendering with GPU vertex buffers, depth testing, original meshes, optional directional lighting, egui menus and glam camera transforms. Window/input integration uses winit through eframe.
- GPU atmosphere follows local time, with animated clouds, sun/moon, stars, morning haze and changing scene illumination.
- Rounded 3D tires with tread grooves and alloy rims on all eleven cars; front wheels steer and tires rotate with actual travel.
- **61 tests with both frontend features**: 47 library tests, seven software desktop tests, four GPU geometry/animation tests and three audio tests. Original CPU fixtures remain independent of the rendering backend.

## Run

To build and play the experimental Windows prototype from the repository root:

```powershell
.\play.ps1
# Or, with a normal Rust installation:
cargo run --release --manifest-path stunts-rs/Cargo.toml --features modern --bin stunts-modern -- --data stunts_dos
# Retain the original software frontend:
.\play.ps1 -Software
```

On Linux, run `sh modern.sh` or use the same Cargo command with `--features modern`.

The game opens at its main menu. Use the mouse to select the track/car and start a race. Driving: **W/Up** accelerate, **S/Down** brake, **A/Left** and **D/Right** steer, **R** reset, **Escape** pause, **H** horn, **M** mute/unmute (GPU frontend on Windows). The pause menu offers resume, restart, main menu and exit. The GPU executable is `stunts-rs/target/release/stunts-modern.exe`; the software frontend remains `stunts-play.exe`. `--track NAME.TRK` and `--car CARXXXX.RES` set initial choices; `--quick-start` bypasses the menu. See [modernization status](docs/modernization.md) and [simulation limits](docs/desktop-prototype.md).

Press **C** during a race to switch between the external camera and the original cockpit. The cockpit loads each car's original `STDA`/`STDB` VGA artwork and palette, with animated steering, gear lever, speedometer and tachometer. It preserves the original 4:3 display proportions. Use `--cockpit` to start with this view selected.

## GPU atmosphere and tires

The sky follows the computer's local time, sampled at startup and advanced in real time. Dawn and dusk bring warm horizon colors; daytime uses a blue sky, while night adds the moon and stars. Procedural clouds move across the sky, and morning haze changes distance visibility. This visual cycle does not fetch live weather or change driving physics. The atmosphere clock keeps advancing while a menu is open; driving and wheel animation pause.

In the main menu, use **Time of day** to choose **Computer time** or **Custom time**, then adjust **Hour** (0–23) and **Min** (0–59). Each new race starts at the chosen time and the cycle continues in real time. You can also use `--time-of-day HOUR`; decimal hours are accepted in the range `0 <= HOUR < 24`.

| Hour | Preview |
| --- | --- |
| `0` | Night |
| `6` | Dawn |
| `12` | Midday |
| `18` | Dusk |

For example, start a midday race directly:

```powershell
cargo run --release --manifest-path stunts-rs/Cargo.toml --features modern --bin stunts-modern -- --data stunts_dos --quick-start --time-of-day 12
```

Tires use the original wheel positions and dimensions for all eleven car models. Rounded shoulders, tread grooves, alloy rims and five spokes replace the provisional flat wheel faces. Front wheels follow the simulation's steering angle; wheel rotation follows horizontal travel, stops when simulation pauses and resets on restart. The LM002 spare stays fixed. These visual upgrades are available in the GPU frontend.

Visible suspension adds double wishbones, uprights, steering links and coil-over dampers with mounting braces. Wheels and suspension follow each contact's simulated compression; front uprights and steering links follow steering without spinning with the tire. The geometry is a procedural approximation fitted to the original wheel records, rather than a reconstruction of each car's actual suspension design. Body panels naturally hide enclosed components.

GPU vegetation uses world-space procedural textures: grass has color patches and fine blades, foliage has clustered leaf detail, and trunks have bark grain. Detail fades with pixel footprint to reduce distant shimmering. Vegetation materials are identified from the original scene records; road, car and suspension materials retain their own appearance.

GPU trees replace the original pyramid-shaped mesh with procedural 3D trunks, buttress roots, tapered branches and alpha-tested leaf sprays. Leaf silhouettes have transparent gaps, visible veins and varied green tones. Tree shape varies deterministically by map position, and geometry uploads once with the static scene. Original tree positions and collision geometry are preserved; palms and cacti retain their original meshes.

The approach follows the [SpeedTree cluster guidance](https://docs.unity.com/en-us/speedtree-modeler/10/clusters) and [glTF alpha coverage guidance](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#alpha-coverage). The implementation generates its own geometry and leaf masks without importing external assets or requiring those tools.

GPU asphalt adds aggregate grain, wear patches and subtle cracks with distance-filtered fine detail. Building walls use masonry joints and framed window panes; roofs have panel/tile seams. Selected windows emit warm light at night. Material tags distinguish these surfaces from vegetation, road markings, dirt and ice.

## Driving audio (Windows GPU frontend)

The GPU frontend synthesizes engine sound from RPM and throttle, with tire squeal during hard cornering/braking, tire and wind noise that grow with speed, rough-surface rolling, gear-change sounds, impacts and landing thumps. Tire effects require ground contact. Sounds fade out in menus and restart clears pending effects.

Hold **H** for the horn, press **M** to mute/unmute, and adjust volume in the main or pause menu. Audio uses the Windows PCM output device on a separate thread, without additional dependencies or downloaded sound assets. If no audio device is available, the menu shows its status and driving remains available. Linux audio output is not implemented yet. These are new synthesized effects, rather than reconstructed DOS audio or recordings of each car's engine.

## Tests and analysis CLI

Run the full suite, including both frontends:

```powershell
cargo test --manifest-path stunts-rs/Cargo.toml --features modern,desktop
```

The GPU tests check scene/car geometry, wheel geometry for all eleven models, steering, rotation from travel and restart behavior. The 61 automated tests are complemented by native DirectX 12 rendering checks for the four periods of day and the tire geometry.

With Rust installed, run the library tests or inspect original resources from the repository root:

```powershell
cargo test --manifest-path stunts-rs/Cargo.toml
cargo run --manifest-path stunts-rs/Cargo.toml -- car stunts_dos/CARPMIN.RES
cargo run --manifest-path stunts-rs/Cargo.toml -- replay stunts_dos/DEFAULT.RPL
cargo run --manifest-path stunts-rs/Cargo.toml -- track stunts_dos/HELL5.TRK
```

To export a native control-kernel trace on Windows:

```powershell
New-Item -ItemType Directory -Force reverse/decoded
cargo build --release --manifest-path stunts-rs/Cargo.toml
.\stunts-rs\target\release\stunts-rs.exe control-trace stunts_dos/CARPMIN.RES 20 150 reverse/decoded/INDY-control-native.csv
```

The output file must not already exist. This CLI command runs control calculations without position integration, suspension, collisions or graphics. Values are raw game quantities, not real-world telemetry. Default library/CLI builds have no third-party runtime dependencies; optional frontends use minifb (`desktop`) or wgpu/egui (`modern`). Optional Python/Unicorn tools regenerate development fixtures.

## Layout

- `stunts-rs/`: reusable Rust library, command-line tool and validation fixtures.
- `stunts_dos/`: original game files, included for analysis and tests.
- `docs/`: findings, formats and exported text inventories.
- `tools/`: Ghidra scripts and optional original-CPU comparison tools.
- `reverse/`: local Ghidra database, reconstructed binaries, caches and reference tools; **excluded from Git**.

## Analysis notes

- [Executable reconstruction and compression](docs/reverse-engineering.md)
- [Tracks, replays and simulation entry points](docs/track-replay-simulation.md)
- [Steering tables and car parameters](docs/steering-car-parameters.md)
- [Gearbox, torque and RPM stages](docs/drivetrain.md)
- [Complete speed/grip kernels and numerical foundations](docs/speed-grip-numerics.md)

Next major work: remaining `update_player_state` physics, original terrain/contact planes, authentic materials and special rendering rules, full replay world-state comparison, opponents and authentic original audio. The experimental solver must not be treated as evidence that those original routines are ported.

## References

- [ReStunts](https://github.com/4d-stunts/restunts)
- [ReStunts2](https://github.com/dstien/restunts2)

The executables and resources in `stunts_dos/` belong to their respective rights holders. Their inclusion does not change ownership of these files.
