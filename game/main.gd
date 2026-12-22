extends Node
## Ties the world, the camera and the interface together, and turns mouse and keys into orders.

@onready var world: GameWorld = $World
@onready var cam: Camera3D = $World/Camera
@onready var hud: Control = $Layer/Hud
@onready var overlay: Control = $Layer/Overlay

var me := -1
var status := {}
var nations: Array = []
var towns: Array = []
var regs: Array = [] ## Refreshed every frame, for banners and selection.
var chosen: Array[int] = []
var province := -1
var shipping := {} ## Set while the player picks a town to send goods to.

var _press := Vector2.ZERO
var _pressed := false
var _drag := "" ## What the held left button is doing: "", "pan", "box" or "orbit".
var _orbit_right := false
var _aim_from := Vector3.ZERO
var _aiming := false
var _slow := 0.0
var _tool := false
var _sounds: Array[AudioStreamPlayer3D] = []


func _ready() -> void:
	world.map_changed.connect(_on_map)
	hud.main = self
	overlay.main = self
	hud.build()
	for i in 8:
		var p := AudioStreamPlayer3D.new()
		p.stream = _clang(0.8 + i * 0.07)
		p.unit_size = 14.0
		p.max_distance = 260.0
		world.add_child(p)
		_sounds.append(p)
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--tool="):
			_tool = true
			add_child(load("res://tools/%s.gd" % a.trim_prefix("--tool=")).new())


func _on_map() -> void:
	var g: ShaderMaterial = world.ground_material
	var water: ShaderMaterial = $World/Water.material_override
	water.set_shader_parameter("mask", g.get_shader_parameter("mask"))
	water.set_shader_parameter("ready", true)
	chosen.clear()
	province = -1
	refresh()
	hud.enter_game()


func refresh() -> void:
	status = world.status()
	var was := me
	me = status.get("me", -1)
	nations = world.nations()
	towns = world.towns()
	if me != was and me >= 0 and me < nations.size():
		cam.jump(towns[nations[me].capital].pos, 230.0)
		hud.log_line("You rule %s. Drag to move the map, Shift+drag to select troops, right-click to march." % nations[me].name, true)
	for c in status.get("chat", []):
		hud.log_line(c.text if c.from == "" else "%s: %s" % [c.from, c.text], c.from != "")
	for n in world.take_news(me):
		hud.log_line(n.text, n.big, n.get("pos"))
	hud.refresh()


## Full speed only while someone plays: a menu or a window in the background needs few frames.
## The world keeps its pace, because its ticks do not depend on frames. Tools always run at full speed.
func _save_power() -> void:
	if _tool:
		return
	var idle: bool = not status.get("ready", false) or not get_window().has_focus()
	Engine.max_fps = 20 if idle else 0


func _process(dt: float) -> void:
	regs = world.regiments()
	chosen = chosen.filter(func(r): return regs.any(func(x): return x.id == r and x.nation == me))
	_slow -= dt
	if _slow <= 0.0:
		_slow = 0.2
		refresh()
		_save_power()
	var g: ShaderMaterial = world.ground_material
	g.set_shader_parameter("far", cam.height_blend())
	$World/Env.environment.fog_density = lerpf(0.55, 0.12, cam.height_blend())
	g.set_shader_parameter("width", clampf(cam.reach * 0.0035, 0.5, 5.0))
	g.set_shader_parameter("chosen", province)
	world.prop_material.set_shader_parameter("focus", Vector3(cam._focus.x, cam._base + 1.0, cam._focus.z))
	world.prop_material.set_shader_parameter("eye", cam.global_position)
	for p in world.take_clashes():
		if cam.global_position.distance_to(p) < 200.0:
			for s in _sounds:
				if not s.playing:
					s.global_position = p
					s.pitch_scale = randf_range(0.8, 1.3)
					s.play()
					break
	overlay.queue_redraw()


func ground_at(screen: Vector2) -> Vector3:
	return world.pick(cam.project_ray_origin(screen), cam.project_ray_normal(screen))


func reg(id: int) -> Dictionary:
	for r in regs:
		if r.id == id:
			return r
	return {}


func pick_regiment(screen: Vector2) -> int:
	var tag: int = overlay.tag_at(screen)
	if tag >= 0:
		return tag
	var g := ground_at(screen)
	return world.regiment_at(g) if g.y > -999.0 and cam.reach < 500.0 else -1


func _unhandled_input(e: InputEvent) -> void:
	if not status.get("ready", false):
		return
	if e is InputEventMouseButton:
		get_viewport().gui_release_focus()
		if e.button_index == MOUSE_BUTTON_LEFT:
			if e.pressed:
				if e.double_click and shipping.is_empty() and pick_regiment(e.position) < 0:
					cam.zoom_at(e.position, 0.5)
					return
				_press = e.position
				_pressed = true
				_drag = "orbit" if e.ctrl_pressed else ""
			elif _pressed:
				_pressed = false
				overlay.box = Rect2()
				if _drag == "box":
					_select_box(Rect2(_press, Vector2.ZERO).expand(e.position), true)
				elif _drag == "":
					_click(e.position, e.shift_pressed)
				cam.release()
				_drag = ""
		elif e.button_index == MOUSE_BUTTON_RIGHT:
			if e.pressed:
				if not shipping.is_empty():
					shipping = {}
				elif chosen.is_empty():
					_orbit_right = true
				else:
					_aim_from = ground_at(e.position)
					_aiming = _aim_from.y > -999.0
			else:
				_orbit_right = false
				if _aiming:
					_aiming = false
					overlay.aim = []
					_command(e.position)
	elif e is InputEventMouseMotion:
		# The button mask catches a release that a panel swallowed.
		if _pressed and e.button_mask & MOUSE_BUTTON_MASK_LEFT:
			_left_drag(e)
		elif _orbit_right and e.button_mask & MOUSE_BUTTON_MASK_RIGHT:
			cam.orbit(e.relative)
		if _aiming:
			var to := ground_at(e.position)
			overlay.aim = [_aim_from, to] if to.distance_to(_aim_from) > 6.0 else []
	elif e is InputEventKey and e.pressed and not e.echo:
		match e.keycode:
			KEY_SPACE: world.set_speed(1 if status.speed == 0 else 0)
			KEY_1: world.set_speed(1)
			KEY_2: world.set_speed(2)
			KEY_3: world.set_speed(4)
			KEY_4: world.set_speed(8)
			KEY_H: world.order_halt(PackedInt32Array(chosen))
			KEY_N: cam.face_north()
			KEY_HOME:
				if me >= 0:
					cam.jump(towns[nations[me].capital].pos)
			KEY_F5: hud.save_game()
			KEY_ENTER, KEY_KP_ENTER: hud.open_chat()
			KEY_ESCAPE:
				if province >= 0 or not chosen.is_empty() or hud.panel_open():
					clear_choice()
				else:
					hud.toggle_menu()


## Dragging moves the map as in Google Maps; Shift boxes troops, Ctrl turns and tilts.
func _left_drag(e: InputEventMouseMotion) -> void:
	if _drag == "" and _press.distance_to(e.position) > 8.0:
		if e.shift_pressed:
			_drag = "box"
		else:
			_drag = "pan"
			cam.grab(_press)
	match _drag:
		"pan": cam.drag_to(e.position)
		"box": overlay.box = Rect2(_press, Vector2.ZERO).expand(e.position)
		"orbit": cam.orbit(e.relative)


func clear_choice() -> void:
	province = -1
	chosen.clear()
	shipping = {}
	hud.close_panel()


func _click(at: Vector2, add: bool) -> void:
	var g := ground_at(at)
	if not shipping.is_empty():
		var to := world.province_at(g)
		if to >= 0 and towns[to].controller == me:
			world.order_ship(shipping.from, to, shipping.good, shipping.amount)
			hud.log_line("Wagon with %s sent to %s" % [hud.GOODS[shipping.good], towns[to].name])
		shipping = {}
		return
	var r := pick_regiment(at)
	if r >= 0 and reg(r).get("nation") == me:
		if not add:
			chosen.clear()
		if r in chosen:
			chosen.erase(r)
		else:
			chosen.append(r)
		province = -1
		hud.close_panel()
		return
	if not add:
		chosen.clear()
	province = world.province_at(g) if g.y > -999.0 else -1
	if me < 0 and province >= 0:
		hud.offer_nation(towns[province].owner)
	elif province >= 0:
		hud.show_province(province)
	else:
		hud.close_panel()


func _select_box(r: Rect2, add: bool) -> void:
	if not add:
		chosen.clear()
	for x in regs:
		if x.nation == me and not cam.is_position_behind(x.pos) and r.has_point(cam.unproject_position(x.pos)):
			if x.id not in chosen:
				chosen.append(x.id)
	if not chosen.is_empty():
		province = -1
		hud.close_panel()


func _command(at: Vector2) -> void:
	var list := PackedInt32Array(chosen)
	var to := ground_at(at)
	var drag := to - _aim_from
	drag.y = 0.0
	if drag.length() < 6.0:
		var foe := pick_regiment(at)
		if foe >= 0 and reg(foe).get("nation") != me and nations[reg(foe).nation].get("war", false):
			world.order_attack(list, foe)
			overlay.ping(reg(foe).pos, Color(1, 0.3, 0.2))
			return
		var mid := Vector3.ZERO
		for r in chosen:
			mid += reg(r).pos
		drag = _aim_from - mid / maxi(chosen.size(), 1)
	world.order_move(list, _aim_from, Vector3(drag.x, 0, drag.z).normalized())
	overlay.ping(_aim_from, Color(0.5, 1, 0.5))


## A short metallic hit, made from noise and a few ringing tones.
func _clang(f: float) -> AudioStreamWAV:
	var w := AudioStreamWAV.new()
	w.format = AudioStreamWAV.FORMAT_16_BITS
	w.mix_rate = 22050
	var d := PackedByteArray()
	d.resize(2 * 5000)
	for i in 5000:
		var t := i / 22050.0
		var s := randf_range(-1, 1) * exp(-t * 90.0) * 0.6
		for k in [2130.0, 3370.0, 4950.0]:
			s += sin(t * TAU * k * f) * exp(-t * 26.0) * 0.16
		d.encode_s16(i * 2, int(clampf(s, -1, 1) * 15000))
	w.data = d
	return w
