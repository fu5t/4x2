shader_type spatial;
render_mode diffuse_lambert, specular_schlick_ggx;
uniform sampler2D noise : filter_linear_mipmap, repeat_enable;
uniform sampler2D mask : filter_linear, repeat_disable, hint_default_black;
uniform bool ready = false;
varying vec3 at;

void vertex() {
	at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
}
void fragment() {
	vec2 p = at.xz;
	float a = texture(noise, p / 60.0 + TIME * 0.010).r;
	float b = texture(noise, p / 41.0 - TIME * 0.013).r;
	bool inside = ready && p.x > 0.0 && p.y > 0.0 && p.x < 2048.0 && p.y < 2048.0;
	float bed = inside ? texture(mask, p / 2048.0).a * 64.0 - 20.0 : -20.0;
	float shallow = smoothstep(-13.0, 0.0, bed);
	// Three flat steps from deep to shallow.
	float step3 = floor(shallow * shallow * 3.0 + a * 0.5) / 3.0;
	vec3 col = mix(vec3(0.035, 0.25, 0.52), vec3(0.12, 0.66, 0.74), clamp(step3, 0.0, 1.0));
	float foam = smoothstep(-1.7, -0.2, bed + sin(TIME * 0.9 + a * 9.0) * 0.5) * step(0.45, a);
	col = mix(col, vec3(0.95, 0.98, 1.0), step(0.5, foam) * 0.85);
	ALBEDO = col * (1.0 + step(0.60, (a + b) * 0.5) * 0.14);
	float k = 1.0 / (1.0 + length(fwidth(p)) * 1.5);
	NORMAL = normalize((VIEW_MATRIX * vec4((a - 0.5) * 0.35 * k, 1.0, (b - 0.5) * 0.35 * k, 0.0)).xyz);
	ROUGHNESS = 0.25;
	SPECULAR = 0.4;
}
