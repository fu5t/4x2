shader_type spatial;
render_mode diffuse_lambert, specular_schlick_ggx;
uniform sampler2D noise : filter_linear_mipmap, repeat_enable;
uniform sampler2D mask : filter_linear, repeat_disable, hint_default_black;
uniform bool ready = false;
varying vec3 at;

// Height of the sea bed in metres. Beyond the map it slopes away, so that no edge shows.
float bed_at(vec2 p) {
	vec2 q = clamp(p, vec2(4.0), vec2(2044.0));
	float h = texture(mask, q / 2048.0).a * 64.0 - 20.0;
	float out_by = distance(p, q);
	if (out_by > 4.0) h = min(h, -2.0);
	float ragged = 90.0 + 240.0 * texture(noise, p / 700.0).r;
	return mix(h, -20.0, smoothstep(0.0, ragged, out_by));
}

void vertex() {
	at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}
void fragment() {
	vec2 p = at.xz;
	float a = texture(noise, p / 60.0 + TIME * 0.010).r;
	float b = texture(noise, p / 41.0 - TIME * 0.013).r;
	float bed = -20.0;
	if (ready) {
		bed = bed_at(p);
		// A hollow that barely reaches below sea level is a dry dip, not a lake.
		float deep = min(min(bed_at(p + vec2(24.0, 0.0)), bed_at(p - vec2(24.0, 0.0))), min(bed_at(p + vec2(0.0, 24.0)), bed_at(p - vec2(0.0, 24.0))));
		if (min(deep, bed) > -1.2) discard;
	}
	float shallow = smoothstep(-13.0, 0.0, bed);
	vec3 col = mix(vec3(0.035, 0.25, 0.52), vec3(0.12, 0.66, 0.74), shallow * shallow);
	float foam = smoothstep(-0.75, -0.15, bed + sin(TIME * 0.9 + a * 9.0) * 0.2 + (b - 0.5) * 0.6);
	col = mix(col, vec3(0.92, 0.98, 1.0), foam * 0.6);
	ALBEDO = col * (1.0 + step(0.60, (a + b) * 0.5) * 0.14);
	float k = 1.0 / (1.0 + length(fwidth(p)) * 1.5);
	NORMAL = normalize((VIEW_MATRIX * vec4((a - 0.5) * 0.35 * k, 1.0, (b - 0.5) * 0.35 * k, 0.0)).xyz);
	ROUGHNESS = 0.25;
	SPECULAR = 0.4;
}
