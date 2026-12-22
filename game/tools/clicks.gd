extends Node
## Presses a panel button slowly while the game runs fast, and checks that the click is not lost.
##   godot --path game -- --tool=clicks

var main: Node


func _ready() -> void:
	main = get_parent()
	var w: GameWorld = main.world
	await _wait(0.5)
	w.host(7, 8, "Clicker", 0)
	while not main.status.get("ready", false):
		await _wait(0.1)
	w.claim(0)
	w.set_speed(8)
	while main.me != 0:
		await _wait(0.1)
	main.hud.show_province(main.nations[0].capital)
	var lost := 0
	for i in 5:
		main.shipping = {}
		await _wait(0.5)
		var b := _find(main.hud, "Send 20")
		if b == null:
			print("no button to press")
			lost += 1
			continue
		var at := b.get_viewport().get_screen_transform() * b.get_global_rect().get_center()
		_mouse(at, true)
		await _wait(1.5)
		_mouse(at, false)
		await _wait(0.2)
		if main.shipping.is_empty():
			lost += 1
	print("clicks lost: %d of 5" % lost)
	get_tree().quit(1 if lost > 0 else 0)


func _find(n: Node, text: String) -> Button:
	for b in n.find_children("*", "Button", true, false):
		if b.text == text and b.is_visible_in_tree():
			return b
	return null


func _mouse(at: Vector2, down: bool) -> void:
	var m := InputEventMouseMotion.new()
	m.position = at
	m.global_position = at
	Input.parse_input_event(m)
	var e := InputEventMouseButton.new()
	e.button_index = MOUSE_BUTTON_LEFT
	e.position = at
	e.global_position = at
	e.pressed = down
	e.button_mask = MOUSE_BUTTON_MASK_LEFT if down else 0
	Input.parse_input_event(e)


func _wait(s: float) -> void:
	await get_tree().create_timer(s).timeout
