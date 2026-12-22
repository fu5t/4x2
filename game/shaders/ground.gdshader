shader_type spatial;
// Ground close up, political map from far away.
render_mode diffuse_lambert_wrap, specular_disabled;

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

// Step at `at`, softened over the change of `v` across one pixel.
float band(float v, float at_v, float soft) {
	float w = max(fwidth(v), soft) * 0.8 + 1e-5;
	return smoothstep(at_v - w, at_v + w, v);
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

	float px = length(fwidth(p));
	// Flat paint with crisp edges: `band` cuts the soft noise into patches, one pixel wide at the border.
	vec3 grass = mix(vec3(0.47, 0.74, 0.31), vec3(0.58, 0.80, 0.35), band(big, 0.5, px / 310.0));
	grass = mix(grass, grass * vec3(0.92, 0.95, 0.92), band(mid, 0.56, px / 47.0));
	grass = mix(grass, vec3(0.70, 0.84, 0.40), band(big * 0.6 + mid * 0.4, 0.62, px / 80.0) * 0.6);
	vec3 col = mix(grass, vec3(0.36, 0.62, 0.30), band(m.g + (mid - 0.5) * 0.4, 0.3, px / 40.0));
	float slope = 1.0 - normalize(up).y;
	// Rock faces: each triangle of the ground takes one shade from the way it looks.
	vec3 facet = normalize(cross(dFdy(at), dFdx(at)));
	float tone = floor(fract(dot(facet, vec3(3.1, 1.7, 2.3))) * 4.0) / 4.0;
	vec3 rock = mix(vec3(0.62, 0.60, 0.68), vec3(0.74, 0.72, 0.76), tone);
	col = mix(col, rock, band(slope + (mid - 0.5) * 0.10, 0.16, px / 60.0));
	col = mix(col, rock * 1.05, band(at.y + mid * 12.0, 38.0, px));
	col = mix(col, vec3(0.97, 0.98, 1.0), band(at.y + (mid - 0.5) * 22.0, 50.0, px) * smoothstep(0.55, 0.45, slope));
	col = mix(vec3(0.98, 0.87, 0.60), col, band(at.y + (mid - 0.5) * 1.5, 1.6, px * 0.2));

	// Fields: strips of crops with furrows.
	float field = band(m.b, 0.5, px / 16.0);
	float strip = fract(sin(floor(p.x / 9.0) * 12.9 + floor(p.y / 14.0) * 78.2) * 43758.5);
	vec3 crop = strip < 0.4 ? vec3(0.98, 0.80, 0.36) : (strip < 0.75 ? vec3(0.66, 0.80, 0.34) : vec3(0.74, 0.52, 0.36));
	float furrow = mix(0.90, 1.0, band(sin(p.x * 5.0), 0.0, px * 5.0));
	col = mix(col, crop * mix(furrow, 0.95, clamp(px * 1.5, 0.0, 1.0)), field);

	float road = band(m.r + (mid - 0.5) * 0.25, 0.5, px / 16.0);
	col = mix(col, vec3(0.87, 0.71, 0.49) * mix(1.0, 0.95, band(fine, 0.55, px / 7.0)), road);
	col = lin(col);

	int id = id_at(p);
	vec4 own = owner(id, 0);
	if (id < 128) {
		vec4 hold = owner(id, 1);
		vec3 flag = own.rgb;
		if (hold.a != own.a && fract((p.x + p.y) / mix(8.0, 26.0, far)) < 0.5) flag = hold.rgb;
		float rim = 0.0, line = 0.0, inner = 0.0;
		// How much of a small ring lies in other provinces tells how close the border is, which gives a smooth line.
		for (int k = 0; k < 8; k++) {
			float a = float(k) * 0.7854 + 0.3;
			vec2 d = vec2(cos(a), sin(a));
			int o = id_at(p + d * width);
			if (o != id) {
				line += 0.125;
				if (owner(o, 0).a != own.a) inner += 0.125;
			}
			if (owner(id_at(p + d * width * 5.0), 0).a != own.a) rim += 0.125;
		}
		line = smoothstep(0.0, 0.4, line);
		inner = smoothstep(0.0, 0.4, inner);
		vec3 flat_col = lin(flag);
		float shade = 0.75 + 0.35 * dot(col, vec3(0.6));
		col = mix(col, flat_col * shade, far * 0.62);
		col = mix(col, flat_col, rim * mix(0.75, 0.9, far));
		col = mix(col, flat_col * 0.25, inner * 0.85);
		col = mix(col, col * 0.45, line * (1.0 - inner) * mix(0.35, 0.8, far));
		if (id == chosen) col = mix(col, vec3(1.0, 0.95, 0.7), 0.10 + 0.12 * far + line * 0.6);
	}
	ALBEDO = col;
	ROUGHNESS = 0.9;
}
