extends Camera3D
## Strategy camera: from standing among the troops to the whole map.

const NEAR := 9.0
const FAR := 1900.0

var focus := Vector3(1024, 0, 1024)
var reach := 420.0 ## Wanted distance from the focus.
var yaw := 0.0
var tilt := 0.0 ## Added by the player to the automatic pitch.
var _reach := 420.0
var _focus := Vector3(1024, 0, 1024)
var _turning := false

@onready var world: GameWorld = get_parent()


## 0 close to the ground, 1 at map height.
func height_blend() -> float:
	return smoothstep(260.0, 760.0, _reach)


func jump(to: Vector3, distance := -1.0) -> void:
	focus = to
	if distance > 0.0:
		reach = distance


func snap() -> void:
	_focus = focus
	_reach = reach


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventMouseButton:
		if e.button_index == MOUSE_BUTTON_MIDDLE:
			_turning = e.pressed
		elif e.pressed and e.button_index in [MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN]:
			var closer: bool = e.button_index == MOUSE_BUTTON_WHEEL_UP
			var before := reach
			reach = clampf(reach * (0.84 if closer else 1.19), NEAR, FAR)
			if closer:
				var hit := world.pick(project_ray_origin(e.position), project_ray_normal(e.position))
				if hit.y > -999.0:
					focus = focus.lerp(hit, 1.0 - reach / before)
	elif e is InputEventMouseMotion and _turning:
		yaw -= e.relative.x * 0.005
		tilt = clampf(tilt + e.relative.y * 0.004, -0.5, 0.6)


func _process(dt: float) -> void:
	var way := Vector2.ZERO
	if get_viewport().gui_get_focus_owner() is not LineEdit:
		way.x = float(Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT)) - float(Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT))
		way.y = float(Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN)) - float(Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP))
		yaw += (float(Input.is_key_pressed(KEY_Q)) - float(Input.is_key_pressed(KEY_E))) * dt * 1.5
	var step := way.rotated(-yaw) * (reach * 0.9 + 12.0) * dt
	focus += Vector3(step.x, 0, step.y)
	focus.x = clampf(focus.x, 0.0, world.map_size())
	focus.z = clampf(focus.z, 0.0, world.map_size())
	var k := 1.0 - exp(-dt * 11.0)
	_reach = lerpf(_reach, reach, k)
	_focus = _focus.lerp(focus, k)

	var auto := lerpf(0.42, 1.15, smoothstep(0.0, 1.0, inverse_lerp(NEAR, 900.0, minf(_reach, 900.0)) ** 0.6))
	var pitch := clampf(auto + tilt, 0.12, 1.5)
	var base := Vector3(_focus.x, maxf(world.height(_focus), 0.0) + 1.5, _focus.z)
	var back := Vector3(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch))
	var eye := base + back * _reach
	eye.y = maxf(eye.y, maxf(world.height(eye), 0.0) + 2.0)
	near = clampf(_reach * 0.02, 0.2, 8.0)
	look_at_from_position(eye, base)
