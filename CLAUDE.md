# Physical Realms

3D multiplayer grand strategy (EU / HOI4 / Vic3 / CK3 in spirit). Everything in the world is physical: each soldier,
worker, wagon and arrow is a simulated body, and goods exist only in a pile, a pair of hands, a wagon, a town or on the ground.

## Where things are

| Path | What | Lines to read first |
|---|---|---|
| `sim/` | The whole game, no graphics, no network. Deterministic. | `state.rs` (all types), `lib.rs` (`step`, `apply`, `refusal`) |
| `net/` | Lockstep server and client. Sends orders, never state. | `lib.rs` (messages) |
| `client/` | Rust to Godot bridge: draws, reads, sends orders. No rules of play. | `lib.rs`; `rig.rs` (body physics), `people.rs`, `mesh.rs` (models) |
| `game/` | Godot 4.7 project: `main.gd` input, `ui/` panels, `shaders/`, `camera.gd` | |
| `server/` | Headless tools: `run`, `hash`, `bench`, `towns`, `map` | |

`docs/ARCHITECTURE.md` explains the design and why. Read it before changing `sim/` or `net/`.

## Rules that keep multiplayer working

- In `sim/`, floats may use only `+ - * /`, `sqrt`, `floor` and comparisons. No `sin`, `cos`, `powf`, `exp`, `HashMap` iteration, time, or thread-dependent order. Random numbers come from `Sim::rng`, or from `math::hash` inside parallel code.
- State changes only in `step` and `apply`. A player action is a new `Cmd`; add its checks to `refusal` so that the interface shows the same reason.
- Orders are untrusted: check every index and float in `apply`.
- After any change to `sim/` or to the messages, raise `PROTOCOL` in `net/src/lib.rs`.

## Commands

```
cargo test -p sim -p net                 # about 30 s
cargo run --release -p server -- run 7 300    # watch the AI play 300 days, as text
cargo run --release -p server -- bench 10000  # tick time in a big battle
./build.sh                               # library for the editor, then: godot --path game
./build.sh windows                       # build/windows/PhysicalRealms.exe (keep client.dll beside it)
godot --path game -- --tool=shots --scene=look|bodies|battle|host|join   # plays by itself, screenshots in user://shots
cargo run --release -p server -- stage 480 b.sav  # a battle about to start; look at it with --scene=clash --save=/full/path/b.sav
godot --path game -- --tool=clicks        # presses a panel button while time runs; no click may be lost
```

Balance numbers: units and buildings in `sim/src/state.rs`, production and taxes in `sim/src/econ.rs`.
Check a balance change with `server run` on seeds 1, 7 and 9: nobody should starve, and wars should end.
