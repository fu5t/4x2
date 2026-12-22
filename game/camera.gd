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
var _base := 0.0 ## Height of the looked-at point, held still while the map is dragged.
var _anchor: Variant = null ## Ground point held under the cursor while dragging.
var _level := 0.0
var _pin: Variant = null ## [screen, ground point] that stays under the cursor while zooming.

@onready var world: GameWorld = get_parent()


## 0 close to the ground, 1 at map height.
func height_blend() -> float:
	return smoothstep(260.0, 760.0, _reach)


func jump(to: Vector3, distance := -1.0) -> void:
	_pin = null
	focus = to
	if distance > 0.0:
		reach = distance


func snap() -> void:
	_focus = focus
	_reach = reach
	_base = maxf(world.height(_focus), 0.0)


## Takes hold of the ground under the cursor; drag_to() then keeps it there.
func grab(screen: Vector2) -> void:
	_pin = null
	focus = _focus
	reach = _reach
	var hit := world.pick(project_ray_origin(screen), project_ray_normal(screen))
	_level = maxf(hit.y, 0.0) if hit.y > -999.0 else _base
	_anchor = _on_level(screen)


func drag_to(screen: Vector2) -> void:
	var at: Variant = _on_level(screen)
	if _anchor == null or at == null:
		return
	var move: Vector3 = _anchor - at
	move.y = 0.0
	focus = _inside(focus + move.limit_length(_reach))
	_focus = focus
	_place()


func release() -> void:
	_anchor = null


func orbit(by: Vector2) -> void:
	yaw -= by.x * 0.005
	tilt = clampf(tilt + by.y * 0.004, -0.5, 0.6)


func face_north() -> void:
	yaw = 0.0
	tilt = 0.0


## Moves closer (factor below 1) or away, keeping the ground under the cursor where it is.
func zoom_at(screen: Vector2, factor: float) -> void:
	reach = clampf(reach * factor, NEAR, FAR)
	var hit := world.pick(project_ray_origin(screen), project_ray_normal(screen))
	_pin = [screen, hit] if hit.y > -999.0 else null


## Where the cursor's ray meets the height that was grabbed; null near the horizon.
func _on_level(screen: Vector2) -> Variant:
	var from := project_ray_origin(screen)
	var dir := project_ray_normal(screen)
	if dir.y > -0.05:
		return null
	return from + dir * ((_level - from.y) / dir.y)


func _inside(p: Vector3) -> Vector3:
	p.x = clampf(p.x, 0.0, world.map_size())
	p.z = clampf(p.z, 0.0, world.map_size())
	return p


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventMouseButton:
		if e.button_index == MOUSE_BUTTON_MIDDLE:
			_turning = e.pressed
		elif e.pressed and e.button_index in [MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN]:
			var notches: float = e.factor if e.factor > 0.0 else 1.0
			zoom_at(e.position, pow(0.84 if e.button_index == MOUSE_BUTTON_WHEEL_UP else 1.19, notches))
	elif e is InputEventMouseMotion and _turning:
		orbit(e.relative)


func _process(dt: float) -> void:
	var way := Vector2.ZERO
	if get_viewport().gui_get_focus_owner() is not LineEdit:
		way.x = float(Input.is_key_pressed(KEY_D) or Input.is_key_pressed(KEY_RIGHT)) - float(Input.is_key_pressed(KEY_A) or Input.is_key_pressed(KEY_LEFT))
		way.y = float(Input.is_key_pressed(KEY_S) or Input.is_key_pressed(KEY_DOWN)) - float(Input.is_key_pressed(KEY_W) or Input.is_key_pressed(KEY_UP))
		yaw += (float(Input.is_key_pressed(KEY_Q)) - float(Input.is_key_pressed(KEY_E))) * dt * 1.5
	if way != Vector2.ZERO:
		_pin = null
	var step := way.rotated(-yaw) * (reach * 0.9 + 12.0) * dt
	focus += Vector3(step.x, 0, step.y)
	focus = _inside(focus)
	var k := 1.0 - exp(-dt * 11.0)
	_reach = lerpf(_reach, reach, k)
	_focus = _focus.lerp(focus, k)
	if _anchor == null:
		_base = lerpf(_base, maxf(world.height(_focus), 0.0), k)
	_place()
	if _pin != null:
		# The pitch changes with the distance, so the point is put back after every step.
		_level = maxf(_pin[1].y, 0.0)
		var at: Variant = _on_level(_pin[0])
		if at != null:
			var move: Vector3 = _pin[1] - at
			move.y = 0.0
			focus = _inside(focus + move)
			_focus = _inside(_focus + move)
			_place()
		if absf(_reach - reach) < reach * 0.002:
			_pin = null


func _place() -> void:
	var auto := lerpf(0.42, 1.15, smoothstep(0.0, 1.0, inverse_lerp(NEAR, 900.0, minf(_reach, 900.0)) ** 0.6))
	var pitch := clampf(auto + tilt, 0.12, 1.5)
	var base := Vector3(_focus.x, _base + 1.5, _focus.z)
	var back := Vector3(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch))
	var eye := base + back * _reach
	eye.y = maxf(eye.y, maxf(world.height(eye), 0.0) + 2.0)
	near = clampf(_reach * 0.02, 0.2, 8.0)
	look_at_from_position(eye, base)
