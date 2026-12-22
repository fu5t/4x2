shader_type spatial;
// Ground close up, political map from far away.
render_mode diffuse_lambert, specular_disabled;

uniform sampler2D ids : filter_nearest, repeat_disable;
uniform sampler2D mask : filter_linear, repeat_disable;
uniform sampler2D pal : filter_nearest, repeat_disable;
uniform sampler2D noise : filter_linear_mipmap, repeat_enable;
uniform float far = 0.0; // 0 close, 1 whole map
uniform float width = 1.0; // border width in metres
uniform int chosen = -1;

const float SIZE = 2048.0;
varying vec3 at;
varying vec3 up;

int id_at(vec2 p) {
	return int(texture(ids, p / SIZE).r * 255.0 + 0.5);
}
vec4 owner(int id, int row) {
	return id > 127 ? vec4(0.0) : texelFetch(pal, ivec2(id, row), 0);
}
vec3 lin(vec3 c) {
	return pow(c, vec3(2.2));
}

void vertex() {
	at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	up = NORMAL;
}

void fragment() {
	vec2 p = at.xz;
	vec4 m = texture(mask, p / SIZE);
	float big = texture(noise, p / 310.0).r;
	float mid = texture(noise, p / 47.0).r;
	float fine = texture(noise, p / 7.0).r;

	vec3 grass = mix(vec3(0.33, 0.42, 0.17), vec3(0.50, 0.53, 0.25), smoothstep(0.3, 0.7, big));
	grass *= 0.78 + 0.30 * mid + 0.18 * fine;
	vec3 col = mix(grass, vec3(0.24, 0.30, 0.13) * (0.7 + 0.5 * mid), smoothstep(0.1, 0.7, m.g));
	float slope = 1.0 - normalize(up).y;
	vec3 rock = mix(vec3(0.40, 0.38, 0.35), vec3(0.54, 0.51, 0.46), fine) * (0.7 + 0.5 * mid);
	col = mix(col, rock, smoothstep(0.10, 0.24, slope + (mid - 0.5) * 0.10));
	col = mix(col, rock * 1.1, smoothstep(30.0, 46.0, at.y + mid * 12.0));
	col = mix(col, vec3(0.93, 0.95, 0.98), smoothstep(46.0, 56.0, at.y + (mid - 0.5) * 22.0) * smoothstep(0.55, 0.25, slope));
	col = mix(vec3(0.76, 0.69, 0.50) * (0.85 + 0.2 * fine), col, smoothstep(0.7, 2.4, at.y + (mid - 0.5) * 1.5));

	// Fields: strips of crops with furrows.
	float field = smoothstep(0.45, 0.6, m.b);
	float strip = fract(sin(floor(p.x / 9.0) * 12.9 + floor(p.y / 14.0) * 78.2) * 43758.5);
	vec3 crop = strip < 0.4 ? vec3(0.76, 0.64, 0.28) : (strip < 0.75 ? vec3(0.52, 0.56, 0.22) : vec3(0.44, 0.33, 0.20));
	float furrow = 0.82 + 0.18 * sin(p.x * 5.0);
	float px = length(fwidth(p));
	col = mix(col, crop * mix(furrow, 0.9, clamp(px * 1.5, 0.0, 1.0)) * (0.85 + 0.3 * mid), field);

	float road = smoothstep(0.42, 0.62, m.r + (mid - 0.5) * 0.25);
	col = mix(col, vec3(0.55, 0.45, 0.32) * (0.8 + 0.3 * fine), road * 0.9);
	col = lin(col);

	int id = id_at(p);
	vec4 own = owner(id, 0);
	if (id < 128) {
		vec4 hold = owner(id, 1);
		vec3 flag = own.rgb;
		if (hold.a != own.a && fract((p.x + p.y) / mix(8.0, 26.0, far)) < 0.5) flag = hold.rgb;
		float rim = 0.0, line = 0.0, inner = 0.0;
		for (int k = 0; k < 8; k++) {
			float a = float(k) * 0.7854;
			vec2 d = vec2(cos(a), sin(a));
			int o = id_at(p + d * width);
			if (o != id) {
				line = 1.0;
				if (owner(o, 0).a != own.a) inner = 1.0;
			}
			if (owner(id_at(p + d * width * 5.0), 0).a != own.a) rim += 0.125;
		}
		vec3 flat_col = lin(flag);
		float shade = 0.75 + 0.35 * dot(col, vec3(0.6));
		col = mix(col, flat_col * shade, far * 0.62);
		col = mix(col, flat_col, rim * mix(0.75, 0.9, far));
		col = mix(col, flat_col * 0.25, inner * 0.85);
		col = mix(col, col * 0.45, line * (1.0 - inner) * mix(0.35, 0.8, far));
		if (id == chosen) col = mix(col, vec3(1.0, 0.95, 0.7), 0.10 + 0.12 * far + line * 0.6);
	}
	ALBEDO = col;
	ROUGHNESS = 1.0;
}
