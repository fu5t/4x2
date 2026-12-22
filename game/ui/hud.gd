extends Control
## Menus, panels and the message log. Built in code so that it stays easy to change.

const GOODS := ["food", "wood", "iron", "arms", "gold"]
const DEALS := ["Alliance", "White peace", "Keep what we hold", "Give up what they hold"]
const TECHS := ["Arms", "Farming", "Trade"]
const MONTHS := ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
const DAYS := [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
const SAVE := "user://autosave.sav"

var main: Node
var _menu: PanelContainer
var _menu_error: Label
var _name: LineEdit
var _addr: LineEdit
var _seed: LineEdit
var _resume: Button
var _top: PanelContainer
var _stats: Label
var _realm: Button
var _date: Label
var _speeds: Array[Button] = []
var _panel: PanelContainer
var _body: VBoxContainer
var _view := "" ## What the side panel shows: "", province, nation, pick.
var _view_id := -1
var _last := ""
var _rows := {} ## Nation number to its button in the list of nations.
var _log: RichTextLabel
var _log_box: PanelContainer
var _log_left := 0.0 ## Seconds until the messages fade out.
var _log_pos: Array = []
var _chat: LineEdit
var _army: PanelContainer
var _army_row: HBoxContainer
var _army_key := ""
var _offers: VBoxContainer
var _offers_key := ""
var _hint: Label


func build() -> void:
	theme = _make_theme()
	_top = _box(self, PRESET_TOP_WIDE)
	var bar := HBoxContainer.new()
	bar.add_theme_constant_override("separation", 14)
	_top.add_child(bar)
	_realm = _button(bar, "", func():
		if main.me >= 0:
			show_nation(main.me)
		else:
			_show("pick", 0))
	_stats = _label(bar, "")
	_stats.size_flags_horizontal = SIZE_EXPAND_FILL
	_date = _label(bar, "")
	for s in [["II", 0], ["1x", 1], ["2x", 2], ["4x", 4], ["8x", 8]]:
		var b := _button(bar, s[0], func(): main.world.set_speed(s[1]))
		b.toggle_mode = true
		b.set_meta("speed", s[1])
		_speeds.append(b)
	_button(bar, "Nations", func(): _show("nations" if main.me >= 0 else "pick", 0))
	_button(bar, "Messages", func(): _log_left = 0.0 if _log_left > 1.0 else 30.0)
	_button(bar, "Menu", toggle_menu)

	_panel = _box(self, PRESET_TOP_LEFT)
	_panel.position = Vector2(10, 56)
	_panel.custom_minimum_size = Vector2(390, 0)
	var scroll := ScrollContainer.new()
	scroll.custom_minimum_size = Vector2(390, 610)
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	_panel.add_child(scroll)
	_body = VBoxContainer.new()
	_body.size_flags_horizontal = SIZE_EXPAND_FILL
	scroll.add_child(_body)

	var low := VBoxContainer.new()
	low.set_anchors_and_offsets_preset(PRESET_BOTTOM_RIGHT)
	low.grow_horizontal = GROW_DIRECTION_BEGIN
	low.grow_vertical = GROW_DIRECTION_BEGIN
	low.position -= Vector2(10, 10)
	low.mouse_filter = MOUSE_FILTER_IGNORE
	add_child(low)
	_offers = VBoxContainer.new()
	low.add_child(_offers)
	_log_box = PanelContainer.new()
	_log_box.visible = false
	low.add_child(_log_box)
	_log = RichTextLabel.new()
	_log.bbcode_enabled = true
	_log.scroll_following = true
	_log.custom_minimum_size = Vector2(400, 24)
	_log.add_theme_font_size_override("normal_font_size", 14)
	_log.meta_clicked.connect(func(m): main.cam.jump(_log_pos[int(m)], 170.0))
	_log_box.add_child(_log)
	_chat = LineEdit.new()
	_chat.placeholder_text = "Message to all players"
	_chat.visible = false
	_chat.text_submitted.connect(func(t):
		if t.strip_edges() != "":
			main.world.chat(t)
		_chat.clear()
		_chat.visible = false)
	low.add_child(_chat)

	_army = _box(self, PRESET_CENTER_BOTTOM)
	_army.grow_horizontal = GROW_DIRECTION_BOTH
	_army.grow_vertical = GROW_DIRECTION_BEGIN
	_army.offset_bottom = -10
	_army_row = HBoxContainer.new()
	_army.add_child(_army_row)

	_hint = _label(self, "")
	_hint.set_anchors_and_offsets_preset(PRESET_CENTER_TOP)
	_hint.position.y = 60
	_hint.grow_horizontal = GROW_DIRECTION_BOTH
	_hint.add_theme_font_size_override("font_size", 20)
	_hint.add_theme_constant_override("outline_size", 6)
	_hint.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.8))

	_build_menu()
	for c in [_top, _panel, _army]:
		c.visible = false


func _build_menu() -> void:
	_menu = _box(self, PRESET_CENTER)
	_menu.grow_horizontal = GROW_DIRECTION_BOTH
	_menu.grow_vertical = GROW_DIRECTION_BOTH
	_menu.custom_minimum_size = Vector2(440, 0)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	_menu.add_child(v)
	_title(v, "PHYSICAL REALMS")
	_name = _field(v, "Your name", "Player")
	_seed = _field(v, "World number (same number, same world)", str(randi() % 9000 + 1000))
	_button(v, "New game (others can join you)", func(): _start(func(): return main.world.host(int(_seed.text), 8, _name.text, 4420)))
	_button(v, "Continue last save", func(): _start(func(): return main.world.host_saved(SAVE, _name.text, 4420)))
	v.add_child(HSeparator.new())
	_addr = _field(v, "Friend's address", "127.0.0.1")
	_button(v, "Join game", func(): _start(func(): return main.world.join(_addr.text, _name.text)))
	v.add_child(HSeparator.new())
	_resume = _button(v, "Back to the game", toggle_menu)
	_resume.visible = false
	_button(v, "Quit", func():
		save_game()
		get_tree().quit())
	_menu_error = _label(v, "")
	_menu_error.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_menu_error.add_theme_color_override("font_color", Color(1, 0.6, 0.5))


func _start(f: Callable) -> void:
	_menu_error.text = "Building the world..."
	await get_tree().process_frame
	await get_tree().process_frame
	_menu_error.text = f.call()


func enter_game() -> void:
	_menu.visible = false
	_resume.visible = true
	_menu_error.text = ""
	_top.visible = true
	if main.me < 0:
		_show("pick", 0)


func toggle_menu() -> void:
	_menu.visible = not _menu.visible


func save_game() -> void:
	if main.status.get("ready", false) and main.world.save(SAVE):
		log_line("Game saved")


func open_chat() -> void:
	_chat.visible = true
	_chat.grab_focus()


# ---- Log ----

func _process(dt: float) -> void:
	# Messages stay while the mouse is on them, then fade so that they do not cover the world.
	var held := _log_box.visible and _log_box.get_global_rect().has_point(get_global_mouse_position())
	_log_left = maxf(_log_left - dt, 2.0 if held else 0.0)
	_log_box.modulate.a = clampf(_log_left, 0.0, 1.0)
	_log_box.visible = _log_left > 0.0
	if _log_box.visible:
		_log.custom_minimum_size.y = clampf(_log.get_content_height(), 24, 190)


func log_line(text: String, big := false, pos: Variant = null) -> void:
	var t := text.replace("[", "[lb]")
	if pos != null:
		_log_pos.append(pos)
		t = "[url=%d]%s[/url]" % [_log_pos.size() - 1, t]
	_log.append_text(("[color=#ffe9a8]%s[/color]\n" if big else "[color=#d5d8dc]%s[/color]\n") % t)
	_log_left = maxf(_log_left, 16.0 if big else 10.0)
	if _log.get_paragraph_count() > 160:
		_log.remove_paragraph(0)


# ---- Refresh, five times a second ----

func refresh() -> void:
	var s: Dictionary = main.status
	if s.get("error", "") != "":
		_menu_error.text = s.error
		_menu.visible = true
	if not s.get("ready", false):
		return
	for b in _speeds:
		b.set_pressed_no_signal(b.get_meta("speed") == s.speed)
	_date.text = date(s.get("day", 0))
	var hint := ""
	if not main.shipping.is_empty():
		hint = "Click the town that should get the %s (right-click to cancel)" % GOODS[main.shipping.good]
	elif s.speed == 0 and not _menu.visible:
		hint = "Paused - press Space" if main.me >= 0 else ""
	_hint.text = hint
	if main.me >= 0:
		var n: Dictionary = main.nations[main.me]
		_realm.text = n.name
		_realm.add_theme_color_override("font_color", n.color.lightened(0.35))
		_stats.text = "Gold %d    Food %d    Wood %d    Iron %d    Arms %d    |    Men %d    People %d    Stability %d" % [
			n.gold, n.goods.food, n.goods.wood, n.goods.iron, n.goods.arms, n.men, n.pop, n.stability]
		if _view == "pick":
			close_panel()
	else:
		_realm.text = "Watching"
		_stats.text = "Choose a nation to play, or just watch"
	_show_offers()
	_show_army()
	if _view != "":
		_fill()


static func date(day: int) -> String:
	var y := 1444 + day / 365
	var d := day % 365
	var m := 0
	while d >= DAYS[m]:
		d -= DAYS[m]
		m += 1
	return "%d %s %d" % [d + 1, MONTHS[m], y]


# ---- Side panel ----

func panel_open() -> bool:
	return _view != ""


func close_panel() -> void:
	_view = ""
	_panel.visible = false


func show_province(p: int) -> void:
	_show("province", p)


func show_nation(n: int) -> void:
	if n >= 0:
		_show("nation", n)


func offer_nation(_n: int) -> void:
	_show("pick", _n)


func _show(what: String, id: int) -> void:
	_view = what
	_view_id = id
	_last = ""
	_panel.visible = true
	_fill()


## Rebuild the panel only when its content changed, so that buttons do not vanish under the mouse.
func _fill() -> void:
	var data: Variant
	match _view:
		"province": data = main.world.province(_view_id)
		"nation": data = main.nations[_view_id]
		_: data = main.nations
	var key := _view
	if _view == "nations" or _view == "pick":
		# The numbers change all the time while the game runs, so they are written into the
		# same buttons: a button that is rebuilt under the mouse loses the click.
		key += str(data.map(func(n): return [n.alive, n.human]))
		if key == _last:
			for n in data:
				if _rows.has(n.id):
					_rows[n.id].text = _nation_line(n)
			return
	else:
		key += _coarse(data)
	if key == _last or (_last != "" and _pressing()):
		return
	_last = key
	for c in _body.get_children():
		_body.remove_child(c)
		c.queue_free()
	match _view:
		"province": _fill_province(data)
		"nation": _fill_nation(data)
		"nations", "pick": _fill_nations()


## A button that is rebuilt between press and release loses the click, so panels wait for the release.
func _pressing() -> bool:
	return Input.is_mouse_button_pressed(MOUSE_BUTTON_LEFT)


## Text of the data with fractions cut off: a change nobody can see is not a change.
func _coarse(v: Variant) -> String:
	if v is float:
		return str(int(v))
	if v is Dictionary:
		return "|".join(v.keys().map(func(k): return str(k) + _coarse(v[k])))
	if v is Array:
		return ",".join(v.map(_coarse))
	return str(v)


func _fill_province(p: Dictionary) -> void:
	if p.is_empty():
		return
	var own: Dictionary = main.nations[p.owner]
	_title(_body, p.name)
	var line := "Owned by %s" % own.name
	if p.controller != p.owner:
		line += ", held by %s" % main.nations[p.controller].name
	_label(_body, line)
	_label(_body, "%d people%s" % [p.pop, ", going hungry" if p.hungry else ""])
	if not p.mine:
		if p.owner != main.me:
			_button(_body, "Diplomacy with %s" % own.name, func(): show_nation(p.owner))
	_head("In the town store")
	for g in 5:
		var k: String = GOODS[g]
		var row := HBoxContainer.new()
		_body.add_child(row)
		var way := "   +%d on the road" % p.incoming[k] if p.incoming[k] >= 1.0 else ""
		var l := _label(row, "%s  %d%s" % [k.capitalize(), p.stock[k], way])
		l.size_flags_horizontal = SIZE_EXPAND_FILL
		if p.mine and p.stock[k] >= 1.0:
			var b := _button(row, "Send 20", func(): main.shipping = {"from": p.id, "good": g, "amount": 20.0})
			b.tooltip_text = "Load a wagon, then click the town it should go to"
	_head("Work sites")
	for t in p.sites:
		var row := HBoxContainer.new()
		_body.add_child(row)
		var l := _label(row, "%s %d: %d workers, %d in the yard" % [t.kind, t.level, t.workers, t.pile])
		l.size_flags_horizontal = SIZE_EXPAND_FILL
		_button(row, "Go", func(): main.cam.jump(t.pos, 60.0))
	if not p.mine:
		return
	_head("Raise troops")
	for u in p.units:
		var b := _button(_body, "%s: %d men, %d arms, %d gold" % [u.name, u.men, u.men, u.gold], func(): main.world.order_recruit(p.id, u.id))
		b.disabled = u.refusal != ""
		b.tooltip_text = u.refusal
	_head("Build")
	if p.has("project"):
		_label(_body, "%s under way: %d wood still needed, %d days of work" % [p.project.name, ceili(p.project.wood), maxi(0, ceili(p.project.days))])
	for x in p.buildings:
		if x.level < 0:
			continue
		var b := _button(_body, "%s %d: %d gold, %d wood" % [x.name, x.level + 1, x.gold, x.wood], func(): main.world.order_build(p.id, x.id))
		b.disabled = x.refusal != ""
		b.tooltip_text = x.refusal


func _person(p: Dictionary) -> String:
	return "%s, %d, %s. Martial %d, stewardship %d, diplomacy %d" % [p.name, p.age, p.trait.to_lower(), p.martial, p.steward, p.diplomacy]


func _fill_nation(n: Dictionary) -> void:
	_title(_body, n.name)
	_wrap("Ruler of house %s: %s" % [n.house, _person(n.ruler)])
	_wrap("Heir: %s" % _person(n.heir))
	_label(_body, "%d provinces, %d people, %d men" % [n.provinces, n.pop, n.men])
	if n.human != "":
		_label(_body, "Played by %s" % n.human)
	var ties := []
	for i in n.relations.size():
		if n.relations[i] == 1:
			ties.append("allied with " + main.nations[i].name)
		elif n.relations[i] == -1:
			ties.append("at war with " + main.nations[i].name)
	if not ties.is_empty():
		_wrap(", ".join(ties).capitalize() if ties.size() == 1 else ", ".join(ties))
	if n.id == main.me:
		_head("Taxes")
		_choice(["Low", "Normal", "High"], n.tax, func(i): main.world.order_tax(i))
		_label(_body, "Low taxes let towns grow. High taxes cost stability.")
		_head("Research: %d of %d" % [n.research, n.tech_cost])
		var names := []
		for i in 3:
			names.append("%s %d" % [TECHS[i], n.tech[i]])
		_choice(names, n.focus, func(i): main.world.order_focus(i))
		return
	if main.me < 0 or not n.alive:
		return
	_head("Diplomacy")
	_label(_body, "Their opinion of us: %+d" % n.get("opinion", 0))
	if n.get("war", false):
		_label(_body, "War score: %+d" % n.score)
		for d in [1, 2, 3]:
			_button(_body, "Offer peace: %s" % DEALS[d].to_lower(), func(): main.world.order_propose(n.id, d))
	elif n.get("ally", false):
		_button(_body, "Break the alliance", func(): main.world.order_break_alliance(n.id))
	else:
		_button(_body, "Offer an alliance", func(): main.world.order_propose(n.id, 0))
		var b := _button(_body, "Declare war", func(): main.world.order_war(n.id))
		if n.get("truce", 0) > 0:
			b.disabled = true
			b.text = "Truce for %d more days" % n.truce


func _fill_nations() -> void:
	_title(_body, "Choose your nation" if _view == "pick" else "Nations")
	if _view == "pick":
		_wrap("Click a nation. Anyone who joins later can take any nation that the computer plays.")
	_rows.clear()
	for n in main.nations:
		if not n.alive:
			continue
		var row := HBoxContainer.new()
		_body.add_child(row)
		var c := ColorRect.new()
		c.color = n.color
		c.custom_minimum_size = Vector2(16, 0)
		row.add_child(c)
		var b := _button(row, _nation_line(n), func():
			if _view == "pick":
				main.world.claim(n.id)
			else:
				show_nation(n.id))
		b.size_flags_horizontal = SIZE_EXPAND_FILL
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.disabled = _view == "pick" and n.human != ""
		_rows[n.id] = b


func _nation_line(n: Dictionary) -> String:
	var tag := ""
	if n.get("war", false):
		tag = "  WAR"
	elif n.get("ally", false):
		tag = "  ally"
	var who: String = "  (%s)" % n.human if n.human != "" else ""
	return "%s: %d provinces, %d men%s%s" % [n.name, n.provinces, n.men, tag, who]


# ---- Offers and army bar ----

func _show_offers() -> void:
	var list: Array = main.nations[main.me].offers if main.me >= 0 else []
	if str(list) == _offers_key or _pressing():
		return
	_offers_key = str(list)
	for c in _offers.get_children():
		c.queue_free()
	for o in list:
		var box := PanelContainer.new()
		_offers.add_child(box)
		var v := VBoxContainer.new()
		box.add_child(v)
		var who: String = main.nations[o.from].name
		_label(v, ["%s offers an alliance", "%s offers peace without gains", "%s wants peace and keeps what it holds", "%s surrenders the towns we hold"][o.deal] % who)
		var row := HBoxContainer.new()
		v.add_child(row)
		_button(row, "Accept", func(): main.world.order_answer(o.from, true))
		_button(row, "Refuse", func(): main.world.order_answer(o.from, false))


func _show_army() -> void:
	var list: Array = main.regs.filter(func(r): return r.id in main.chosen)
	_army.visible = not list.is_empty()
	var key := ""
	for r in list:
		key += "%d:%d:%d:%d " % [r.id, r.men, r.morale / 5, r.supply / 3]
	if key == _army_key or _pressing():
		return
	_army_key = key
	for c in _army_row.get_children():
		_army_row.remove_child(c)
		c.queue_free()
	for r in list.slice(0, 9):
		var b := _button(_army_row, "%s\n%d of %d\nMorale %d\nFood %d days" % [main.world.regiment_name(r.id), r.men, r.max, r.morale, r.supply], func():
			main.chosen = [r.id] as Array[int]
			main.cam.jump(r.pos))
		b.tooltip_text = "Click to pick only this one. Killed %d so far." % r.kills
	if list.size() > 9:
		_label(_army_row, "and %d more" % (list.size() - 9))
	var v := VBoxContainer.new()
	_army_row.add_child(v)
	_button(v, "Halt (H)", func(): main.world.order_halt(PackedInt32Array(main.chosen)))
	if list.size() == 1:
		_button(v, "Disband", func(): main.world.order_disband(list[0].id))


# ---- Small helpers ----

func _make_theme() -> Theme:
	var t := Theme.new()
	t.default_font_size = 15
	var back := StyleBoxFlat.new()
	back.bg_color = Color(0.09, 0.10, 0.12, 0.93)
	back.border_color = Color(0.55, 0.45, 0.27)
	back.set_border_width_all(1)
	back.set_corner_radius_all(4)
	back.set_content_margin_all(10)
	t.set_stylebox("panel", "PanelContainer", back)
	for s in [["normal", Color(0.19, 0.20, 0.23)], ["hover", Color(0.29, 0.28, 0.27)], ["pressed", Color(0.45, 0.36, 0.20)], ["disabled", Color(0.14, 0.15, 0.17)]]:
		var b := StyleBoxFlat.new()
		b.bg_color = s[1]
		b.set_corner_radius_all(3)
		b.content_margin_left = 10
		b.content_margin_right = 10
		b.content_margin_top = 4
		b.content_margin_bottom = 4
		t.set_stylebox(s[0], "Button", b)
	t.set_color("font_disabled_color", "Button", Color(0.55, 0.55, 0.55))
	return t


func _box(parent: Node, preset: LayoutPreset) -> PanelContainer:
	var p := PanelContainer.new()
	parent.add_child(p)
	p.set_anchors_and_offsets_preset(preset)
	return p


func _label(parent: Node, text: String) -> Label:
	var l := Label.new()
	l.text = text
	parent.add_child(l)
	return l


func _wrap(text: String) -> void:
	_label(_body, text).autowrap_mode = TextServer.AUTOWRAP_WORD_SMART


func _title(parent: Node, text: String) -> void:
	_label(parent, text).add_theme_font_size_override("font_size", 24)


func _head(text: String) -> void:
	var l := _label(_body, text)
	l.add_theme_color_override("font_color", Color(0.93, 0.80, 0.52))
	l.add_theme_font_size_override("font_size", 17)


func _button(parent: Node, text: String, f: Callable) -> Button:
	var b := Button.new()
	b.text = text
	b.focus_mode = FOCUS_NONE
	b.pressed.connect(f)
	parent.add_child(b)
	return b


func _field(parent: Node, text: String, value: String) -> LineEdit:
	_label(parent, text)
	var e := LineEdit.new()
	e.text = value
	parent.add_child(e)
	return e


func _choice(names: Array, on: int, f: Callable) -> void:
	var row := HBoxContainer.new()
	_body.add_child(row)
	for i in names.size():
		var b := _button(row, names[i], f.bind(i))
		b.toggle_mode = true
		b.set_pressed_no_signal(i == on)
