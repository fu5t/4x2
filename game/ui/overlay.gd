extends Control
## Everything drawn over the 3D view: names, unit counters, selection and order marks.

const KIND := ["Sp", "Sw", "Ar", "Ca"]

var main: Node
var box := Rect2()
var aim: Array = []
var _tags: Array = [] ## Screen rectangles of the unit counters, for clicking.
var _pings: Array = []


func ping(at: Vector3, c: Color) -> void:
	_pings.append([at, c, Time.get_ticks_msec()])


func tag_at(p: Vector2) -> int:
	for i in range(_tags.size() - 1, -1, -1):
		if _tags[i][0].has_point(p):
			return _tags[i][1]
	return -1


func _text(at: Vector2, s: String, px: int, c: Color, edge := Color(0, 0, 0, 0.75)) -> void:
	var f := get_theme_default_font()
	var o := at - Vector2(f.get_string_size(s, HORIZONTAL_ALIGNMENT_LEFT, -1, px).x * 0.5, 0)
	draw_string_outline(f, o, s, HORIZONTAL_ALIGNMENT_LEFT, -1, px, maxi(px / 4, 3), edge)
	draw_string(f, o, s, HORIZONTAL_ALIGNMENT_LEFT, -1, px, c)


func _ring(at: Vector3, r: float, c: Color, w := 2.0) -> void:
	var cam: Camera3D = main.cam
	var pts := PackedVector2Array()
	for i in 25:
		var a := i / 24.0 * TAU
		var p := at + Vector3(cos(a) * r, 0, sin(a) * r)
		p.y = maxf(main.world.height(p), 0.0) + 0.2
		if cam.is_position_behind(p):
			return
		pts.append(cam.unproject_position(p))
	draw_polyline(pts, c, w, true)


func _draw() -> void:
	_tags.clear()
	if main == null or main.nations.is_empty():
		return
	var cam: Camera3D = main.cam
	var view := Rect2(Vector2.ZERO, size).grow(60)
	var far: float = cam.height_blend()
	var piles := _piles(cam, view)
	# Names move aside for unit counters and for each other.
	var taken: Array[Rect2] = []
	for q in piles:
		taken.append(Rect2(q.at - Vector2(31, 34), Vector2(62, 38)))
	_names(cam, view, far, taken)

	for r in main.chosen:
		var x: Dictionary = main.reg(r)
		if x.is_empty():
			continue
		_ring(x.pos, 9.0, Color(1, 0.95, 0.6, 0.9))
		if x.moving:
			_ring(x.goal, 4.0, Color(0.6, 1, 0.6, 0.7), 1.5)
	_counters(piles)

	var now := Time.get_ticks_msec()
	_pings = _pings.filter(func(p): return now - p[2] < 700)
	for p in _pings:
		var t: float = (now - p[2]) / 700.0
		_ring(p[0], 2.0 + 10.0 * t, Color(p[1], 1.0 - t), 3.0)
	if aim.size() == 2:
		var a := cam.unproject_position(aim[0])
		var b := cam.unproject_position(aim[1])
		draw_line(a, b, Color(0.6, 1, 0.6), 3.0, true)
		var d := (b - a).normalized() * 14.0
		draw_line(b, b - d.rotated(0.5), Color(0.6, 1, 0.6), 3.0, true)
		draw_line(b, b - d.rotated(-0.5), Color(0.6, 1, 0.6), 3.0, true)
	if box.has_area():
		draw_rect(box, Color(1, 0.95, 0.6, 0.12))
		draw_rect(box, Color(1, 0.95, 0.6, 0.8), false, 1.5)


## The nearest free place for a name around `p`, or `p` itself when there is none. Marks it as taken.
func _free(p: Vector2, s: String, px: int, taken: Array[Rect2]) -> Vector2:
	var w := get_theme_default_font().get_string_size(s, HORIZONTAL_ALIGNMENT_LEFT, -1, px)
	var step := px * 0.7 + 5.0
	for dy in [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5]:
		var r := Rect2(p.x - w.x * 0.5, p.y + dy * step - px, w.x, px * 1.25)
		if not taken.any(func(t): return t.intersects(r)):
			taken.append(r)
			return p + Vector2(0, dy * step)
	return p


func _names(cam: Camera3D, view: Rect2, far: float, taken: Array[Rect2]) -> void:
	if far > 0.55:
		var spots := {}
		for t in main.towns:
			var s: Array = spots.get(t.owner, [Vector3.ZERO, 0])
			spots[t.owner] = [s[0] + t.pos, s[1] + 1]
		for n in spots:
			var p := cam.unproject_position(spots[n][0] / spots[n][1])
			var px := int(clampf(15.0 + spots[n][1] * 1.6, 16, 34))
			var s: String = main.nations[n].name.to_upper()
			p = _free(p, s, px, taken)
			_text(p, s, px, Color(1, 1, 1, (far - 0.55) * 2.2), Color(0, 0, 0, (far - 0.55) * 1.4))
	for t in main.towns:
		if cam.is_position_behind(t.pos):
			continue
		var p := cam.unproject_position(t.pos + Vector3(0, 16, 0))
		if not view.has_point(p):
			continue
		var d := cam.global_position.distance_to(t.pos)
		if d < 900.0 or t.capital:
			var fade := clampf((1500.0 - d) / 500.0, 0.0, 1.0) * (1.0 - far * 0.35)
			if fade > 0.05:
				var s: String = ("★ " if t.capital else "") + t.name
				var px := 17 if t.capital else 14
				p = _free(p, s, px, taken)
				_text(p, s, px, Color(1, 0.98, 0.9, fade), Color(0, 0, 0, fade * 0.7))
				if t.hungry and t.controller == main.me:
					_text(p + Vector2(0, 15), "hungry", 11, Color(1, 0.6, 0.4, fade))
		if t.capture > 0.0:
			var w := 60.0
			var c: Color = main.nations[t.capturer].color if t.capturer < main.nations.size() else Color.GRAY
			draw_rect(Rect2(p.x - w / 2, p.y + 6, w, 6), Color(0, 0, 0, 0.7))
			draw_rect(Rect2(p.x - w / 2, p.y + 6, w * t.capture / 100.0, 6), c)


func _piles(cam: Camera3D, view: Rect2) -> Array:
	# At map height the units of one nation that stand together share one counter.
	var piles := {}
	var merge: bool = cam.reach > 420.0
	for x in main.regs:
		var up := Vector3(0, 6.5, 0)
		if cam.is_position_behind(x.pos + up):
			continue
		var p := cam.unproject_position(x.pos + up)
		if not view.has_point(p):
			continue
		var key: Variant = x.id
		if merge:
			for k in piles:
				if piles[k].nation == x.nation and piles[k].at.distance_to(p) < 58.0:
					key = k
					break
		if key in piles:
			var q: Dictionary = piles[key]
			q.men += x.men
			q.ids.append(x.id)
			q.morale = minf(q.morale, x.morale)
			q.fight = q.fight or x.fighting
		else:
			piles[key] = {"at": p, "men": x.men, "ids": [x.id], "nation": x.nation, "kind": x.kind,
				"morale": x.morale, "rout": x.routing, "fight": x.fighting, "supply": x.supply}
	var order: Array = piles.values()
	# Counters that would cover each other are stacked upwards. The player's own keep their place.
	order.sort_custom(func(a, b): return a.nation == main.me and b.nation != main.me)
	var used: Array[Rect2] = []
	for q in order:
		q.foot = q.at
		for i in 8:
			var r := Rect2(q.at - Vector2(29, 34), Vector2(58, 36)) if q.fight or q.rout else Rect2(q.at - Vector2(29, 22), Vector2(58, 24))
			var hit := used.filter(func(u): return u.intersects(r))
			if hit.is_empty() or i == 7:
				used.append(r)
				break
			q.at.y = hit.map(func(u): return u.position.y).min() - 3.0
	return order


func _counters(piles: Array) -> void:
	var f := get_theme_default_font()
	for q in piles:
		var picked: bool = q.ids.any(func(i): return i in main.chosen)
		var c: Color = main.nations[q.nation].color
		if q.foot.y - q.at.y > 4.0:
			draw_line(q.at, q.foot, Color(c, 0.8), 1.5, true)
		var tag := Rect2(q.at - Vector2(27, 20), Vector2(54, 18))
		_tags.append([tag.grow(4), q.ids[0]])
		draw_rect(tag.grow(2 if picked else 1), Color(1, 0.95, 0.6) if picked else Color(0, 0, 0, 0.8))
		draw_rect(tag, c.darkened(0.35))
		draw_rect(Rect2(tag.position, Vector2(18, 18)), c)
		var ink := Color.BLACK if c.get_luminance() > 0.45 else Color.WHITE
		draw_string(f, tag.position + Vector2(2, 13), KIND[q.kind] if q.ids.size() == 1 else "x%d" % q.ids.size(), HORIZONTAL_ALIGNMENT_LEFT, -1, 11, ink)
		draw_string(f, tag.position + Vector2(22, 14), str(q.men), HORIZONTAL_ALIGNMENT_LEFT, -1, 13, Color.WHITE)
		draw_rect(Rect2(tag.position + Vector2(0, 18), Vector2(54, 3)), Color(0, 0, 0, 0.8))
		draw_rect(Rect2(tag.position + Vector2(0, 18), Vector2(54.0 * q.morale / 100.0, 3)), Color(0.9, 0.3, 0.2).lerp(Color(0.4, 0.9, 0.4), q.morale / 100.0))
		if q.rout:
			_text(tag.position + Vector2(27, -4), "fleeing", 11, Color(1, 0.8, 0.7))
		elif q.fight:
			_text(tag.position + Vector2(27, -4), "fighting", 11, Color(1, 0.75, 0.4))
		elif q.nation == main.me and q.supply < 3.0:
			_text(tag.position + Vector2(27, -4), "no food", 11, Color(1, 0.6, 0.4))
