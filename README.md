# Physical Realms

A 3D multiplayer grand strategy game where everything physically exists. Soldiers march, collide and fall one by one.
Hay is cut by a farmhand, carried to the yard, loaded on a wagon and driven to town, and an enemy can take it on the way.

## Play on Windows

Keep `PhysicalRealms.exe` and `client.dll` in the same folder and start the exe.

**With friends:** one player presses "New game". The others enter that player's address and press "Join game", at any time.
On the same home network the address is the host's local IP. Over the internet the host must forward TCP port 4420 on the
router, or everyone can use a free virtual network such as Tailscale. All players need the same build.

| Control | Action |
|---|---|
| Drag, W A S D | Move the map |
| Wheel, double-click | Zoom towards the cursor |
| Ctrl+drag, middle-drag, right-drag with nothing selected, Q E | Turn and tilt |
| N, Home | Face north again, go to your capital |
| Click, Shift+click, Shift+drag | Select regiments |
| Right-click | March there, or attack an enemy regiment |
| Right-drag | March there and face that way |
| H | Halt |
| Space, 1 2 3 4 | Pause, speed |
| Click a town | Build, raise troops, send goods |
| Enter | Chat |
| F5, Esc | Save, menu |

For development see `CLAUDE.md`.
