extends Node
## Plays the game without a person and takes screenshots, to check looks, orders and multiplayer.
##   godot --path game -- --tool=shots [--scene=look|battle|bodies|motion|clash|host|join|speed] [--port=N]
## Pictures go to user://shots.

var main: Node
var w: GameWorld
var opts := {"scene": "look", "port": "0"}


func _ready() -> void:
	main = get_parent()
	w = main.world
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=")
		if kv.size() == 2:
			opts[kv[0]] = kv[1]
	DirAccess.make_dir_recursive_absolute("user://shots")
	await _wait(2)
	if opts.scene == "join":
		print("join: ", w.join("127.0.0.1:" + opts.port, "Second"))
	else:
		await _shot("menu")
		if opts.scene == "clash":
			print("host: ", w.host_saved(opts.save, "First", int(opts.port)))
		else:
			print("host: ", w.host(7, 8, "First", int(opts.port)))
	while not main.status.get("ready", false):
		await _wait(1)
	await _wait(3)
	await call(opts.scene)
	get_tree().quit()


func look() -> void:
	await _take(0)
	var home: Vector3 = main.towns[main.nations[0].capital].pos
	await _until(40)
	await _view("town", home, 120.0)
	await _view("realm", home, 420.0)
	await _view("map", Vector3(1024, 0, 1024), 1700.0)
	await _view("ground", home, 26.0)
	main.hud.show_province(main.nations[0].capital)
	await _view("farm", w.province(main.nations[0].capital).sites[0].pos, 45.0)
	main.hud.show_nation(3)
	await _view("nation", home, 200.0)


## Frames per second at several heights. Start with --disable-vsync to see the real limit.
func speed() -> void:
	await _take(0)
	print("graphics: ", RenderingServer.get_video_adapter_name(), ", window ", get_viewport().get_visible_rect().size)
	await _until(20)
	var home: Vector3 = main.towns[main.nations[0].capital].pos
	for v in [["speed_ground", home, 26.0], ["speed_town", home, 120.0], ["speed_realm", home, 420.0], ["speed_map", Vector3(1024, 0, 1024), 1700.0]]:
		await _view(v[0], v[1], v[2])
		await _rate(v[0])


## March on the nearest foreign capital, and watch the first fight anywhere.
func battle() -> void:
	await _take(0)
	var home: Vector3 = main.towns[main.nations[0].capital].pos
	var foe := -1
	var best := 1e9
	for n in main.nations:
		var d: float = main.towns[n.capital].pos.distance_to(home)
		if n.id != 0 and d < best:
			best = d
			foe = n.id
	w.order_war(foe)
	await _until(2)
	var mine: Array = main.regs.filter(func(r): return r.nation == 0).map(func(r): return r.id)
	var goal: Vector3 = main.towns[main.nations[foe].capital].pos
	w.order_move(PackedInt32Array(mine), goal, goal - home)
	w.set_speed(8)
	var hot := {}
	var said := 0
	w.hide() # Nothing to look at on the way, so do not draw it.
	while hot.is_empty() and main.status.day < 400:
		await _wait(1)
		if main.status.day >= said:
			said += 20
			for r in main.regs:
				if r.nation == 0:
					print("day %d: unit %d at %s, %d men, morale %d, supply %d, to go %d m" % [main.status.day, r.id, Vector3i(r.pos), r.men, r.morale, r.supply, r.pos.distance_to(goal)])
		for r in main.regs:
			if r.fighting and r.men > 20 and main.regs.any(func(o): return o.nation != r.nation and o.fighting and o.men > 20 and o.pos.distance_to(r.pos) < 18.0):
				hot = r
	w.show()
	w.set_speed(1)
	if hot.is_empty():
		print("no battle happened by day ", main.status.day)
		return
	print("battle on day ", main.status.day)
	var t: int = main.status.tick
	main.hud.hide()
	for i in 6:
		while main.status.tick < t + i * 40:
			await _wait(1)
		# The regiments move on; follow the fight.
		for r in main.regs:
			if r.id == hot.id:
				hot = r
		await _view("battle%d" % i, hot.pos, [38.0, 14.0, 14.0, 24.0, 11.0, 70.0][i])


## Close-ups of soldiers, workers and wagons, to judge how bodies move.
func bodies() -> void:
	await _take(0)
	await _until(6)
	main.hud.hide()
	for kind in 4:
		for r in main.regs:
			if r.nation == 0 and r.kind == kind:
				await _view("still%d" % kind, r.pos, 9.0)
				w.order_move(PackedInt32Array([r.id]), r.pos + Vector3(-40, 0, 60), Vector3(0, 0, 1))
				break
	for i in 60:
		await _wait(1)
	for kind in 4:
		for r in main.regs:
			if r.nation == 0 and r.kind == kind:
				await _view("march%d" % kind, r.pos, 9.0)
				break
	await _view("work", w.province(main.nations[0].capital).sites[0].pos, 14.0)


## A staged battle, from `cargo run --release -p server -- stage 480 battle.sav` and --save=battle.sav.
func clash() -> void:
	await _take(0)
	main.hud.hide()
	var at: Vector3 = main.towns[0].pos
	var i := 0
	for d in [[60, 60.0], [100, 16.0], [130, 11.0], [150, 11.0], [180, 14.0], [240, 9.0], [300, 30.0]]:
		while main.status.tick < d[0]:
			await _wait(1)
		var hot: Array = main.regs.filter(func(r): return r.fighting)
		if hot.size() > 0:
			at = hot[i % hot.size()].pos
		await _view("clash%d" % i, at, d[1])
		await _rate("clash%d" % i)
		i += 1


## Frames of a march in quick succession, to judge movement. Use a small --resolution so that time runs evenly.
func motion() -> void:
	await _take(0)
	await _until(6)
	main.hud.hide()
	main.overlay.hide()
	var id: int = main.regs.filter(func(r): return r.nation == 0 and r.kind == 1)[0].id
	var at: Vector3 = main.regs.filter(func(r): return r.id == id)[0].pos
	w.order_move(PackedInt32Array([id]), at + Vector3(80, 0, 40), Vector3(1, 0, 0))
	var pics := []
	var t := Time.get_ticks_msec()
	while Time.get_ticks_msec() - t < 9000:
		for r in main.regs:
			if r.id == id:
				main.cam.jump(r.pos + Vector3(0, 0, 3), 9.0)
				main.cam.fov = 22.0
				main.cam.snap()
		await RenderingServer.frame_post_draw
		if Time.get_ticks_msec() - t > 3000:
			pics.append(get_viewport().get_texture().get_image())
	print("motion: %d frames in 6 s" % pics.size())
	for i in pics.size():
		pics[i].save_png("user://shots/motion%03d.png" % i)


func host() -> void:
	await _take(0)
	w.set_speed(4)
	while main.status.players.size() < 2:
		await _wait(1)
	var t: int = main.status.tick
	while main.status.tick < t + 400:
		await _wait(1)
	await _view("host", main.towns[main.nations[0].capital].pos, 150.0)
	print("host sees players ", main.status.players, " error '", main.status.error, "'")
	while main.status.players.size() > 1:
		await _wait(1)


func join() -> void:
	await _take(1)
	var mine: Array = main.regs.filter(func(r): return r.nation == 1).map(func(r): return r.id)
	var to: Vector3 = main.towns[main.nations[1].capital].pos + Vector3(60, 0, 60)
	w.order_move(PackedInt32Array(mine), to, Vector3(1, 0, 0))
	var t: int = main.status.tick
	while main.status.tick < t + 300:
		await _wait(1)
	await _view("join", main.towns[main.nations[1].capital].pos, 150.0)
	print("join sees players ", main.status.players, " error '", main.status.error, "'")


func _take(n: int) -> void:
	w.claim(n)
	w.set_speed(1)
	while main.me != n:
		await _wait(1)


func _until(day: int) -> void:
	w.set_speed(8)
	while main.status.day < day:
		await _wait(1)
	w.set_speed(1)


func _view(name: String, at: Vector3, distance: float) -> void:
	main.cam.jump(at, distance)
	main.cam.snap()
	# The slowest of the next frames shows whether jumping the view makes the game stutter.
	var worst := 0
	for i in 12:
		var t := Time.get_ticks_usec()
		await _wait(1)
		worst = maxi(worst, Time.get_ticks_usec() - t)
	print("%s: slowest frame after the jump %.1f ms" % [name, worst / 1000.0])
	await _shot(name)
	print("%s: %d triangles, %d draw calls, script and update %.1f ms, bodies %d, sim %.1f ms" % [name,
		Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME),
		Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME),
		Performance.get_monitor(Performance.TIME_PROCESS) * 1000.0, main.status.bodies, main.status.cost])


func _rate(name: String) -> void:
	var t := Time.get_ticks_msec()
	var n := 0
	while Time.get_ticks_msec() - t < 2000:
		await _wait(1)
		n += 1
	print("%s: %d frames per second" % [name, n / 2])


func _wait(n: int) -> void:
	for i in n:
		await get_tree().process_frame


func _shot(name: String) -> void:
	if DisplayServer.get_name() == "headless":
		return
	await RenderingServer.frame_post_draw
	var t := Time.get_ticks_usec()
	get_viewport().get_texture().get_image().save_png("user://shots/%s.png" % name)
	print("%s: saving the picture took %.1f ms" % [name, (Time.get_ticks_usec() - t) / 1000.0])
