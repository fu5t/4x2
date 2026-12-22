# Architecture

## Goal

Thousands of physical soldiers, workers and wagons in one world, shared by several players, on ordinary PCs.

## Choices

**Lockstep, not state replication.** Ten thousand moving bodies cannot be sent to every player ten times a second.
Instead every PC runs the same simulation and only orders are sent. This costs a few kB/s whatever the size of the war.
The price is that the simulation must give identical bits everywhere, which is why `sim/` has strict rules about floats.
Verified: the Windows and Linux builds print the same checksums (`server hash`).

**Own physics, not a physics engine.** General engines are too slow for this many bodies and are not deterministic
across thread counts. `sim/src/phys.rs` handles only what is needed: discs with mass, limited force, contact and momentum exchange,
ballistic arrows, slopes, and solid houses. Bodies are read in parallel from the old state and written to new state, so the
number of threads cannot change the result.

**Rust and Godot.** Rust for the simulation, where speed and exactness matter. Godot for rendering, windows and
interface. Scenes, shaders and scripts are all text, and models are built in code (`client/src/mesh.rs`), so there are no
binary assets to manage.

## A tick (0.1 s at normal speed, 20 ticks a day)

`Sim::step`: orders, AI, regiments, workers, wagons, physics and fighting, towns, then a slice of the daily work.

## Network

- The server (`net/src/server.rs`) puts orders into ticks and sends the same stream to all. It never simulates.
  Whoever hosts runs it inside the game.
- Every 10 ticks each player reports a checksum. If one differs, all but the longest-connected player reload from that player.
- A late joiner gets a snapshot from that same player and the ticks since. The map is rebuilt from the seed.
- The server waits for the slowest PC, so nobody falls behind for good.
- Anyone may take any nation that the computer plays, at any time. The AI takes over when they leave.
- The nation of an order comes from the connection, not from the message.

## Drawing

The simulation thread publishes a copy of the world per tick. The window thread blends between the last two copies and fills
one instance buffer per model.

**Bodies are physical, not animated.** Within 260 m of the camera (`client/src/crew.rs`) every man, horse, cart and banner
is a set of 12 to 29 points with mass (`client/src/rig.rs`): springy muscles pull them towards a pose, planted feet
carry the hips, a step is a throw towards the next foothold, blows are impulses, and death switches the muscles off. There are no animation clips. The points go to the graphics card in
one texture, and `game/shaders/rig.gdshader` bends the models of `client/src/people.rs` around them. This follows the
simulation and never feeds back into it, so it needs no determinism and no network. Farther away each figure is a weight on
a springy stick (`rig::Stick`), drawn by `unit.gdshader`. 2,000 near bodies cost about 1.7 ms per frame on one core.

**Look:** big heads, bean bodies, rubber limbs, flat bright paint with crisp edges, soft light, no textures.

## Not there yet

Rivers and bridges, naval units, trade between nations, marriages and vassals, laws and parties, more unit types,
sieges with walls and engines, music, a server list, and connection through routers without port forwarding.
