shader_type spatial;
// Bodies moved by client/src/rig.rs. Every instance owns a row of points in `points`; UV.x of a vertex names the
// part it belongs to and UV.y how far along a limb it lies. Limbs are curves through hip, knee and foot, so they
// bend like rubber. The instance matrix holds raw values:
//   [0] first point, metres travelled   [1] carrying, dead   [2] seed   [3] position, not used here
render_mode skip_vertex_transform, diffuse_lambert_wrap, specular_disabled;

uniform sampler2D points : filter_nearest, repeat_disable;
varying vec3 paint;

vec3 at(int first, int i) {
	int k = first + i;
	return texelFetch(points, ivec2(k & 1023, k >> 10), 0).xyz;
}
// Back, right front and left front of a stiff body give its three axes.
mat3 trunk(vec3 back, vec3 r, vec3 l) {
	vec3 z = normalize((r + l) * 0.5 - back);
	vec3 x = normalize(r - l);
	vec3 y = normalize(cross(z, x));
	return mat3(cross(y, z), y, z);
}
void limb(vec3 a, vec3 joint, vec3 b, float t, vec3 hint, inout vec3 p, inout vec3 n) {
	vec3 c = joint * 2.0 - (a + b) * 0.5;
	// Keep some of the corner out of the curve, or a tight bend would swing wide.
	c = mix(joint, c, 0.6);
	vec3 o = mix(mix(a, c, t), mix(c, b, t), t);
	vec3 y = normalize(mix(c - a, b - c, t) + vec3(0.0, 1e-4, 0.0));
	vec3 x = normalize(cross(y, hint) + vec3(1e-4, 0.0, 0.0));
	mat3 m = mat3(x, y, cross(x, y));
	p = o + m * p;
	n = m * n;
}

void vertex() {
	int first = int(MODEL_MATRIX[0].x + 0.5);
	float carry = MODEL_MATRIX[1].x;
	float seed = MODEL_MATRIX[2].x;
	int part = int(UV.x + 0.5);
	float t = UV.y;
	vec3 p = VERTEX;
	vec3 n = NORMAL;

	if (part < 11 || part == 24 || part == 25) {
		vec3 hip = at(first, 0), sr = at(first, 1), sl = at(first, 2);
		vec3 neck = (sr + sl) * 0.5;
		vec3 up = normalize(neck - hip);
		vec3 x = normalize(sr - sl);
		vec3 z = normalize(cross(x, up));
		mat3 m = mat3(cross(up, z), up, z);
		if (part == 0) {
			// The belly follows the hips, the chest follows the shoulders: the body twists and stretches.
			p.y *= distance(neck, hip) / 0.52;
			p = hip + m * p;
			n = m * n;
		} else if (part == 1) {
			vec3 h = at(first, 3);
			vec3 y = normalize(h - neck);
			vec3 hx = normalize(cross(y, m[2]));
			mat3 f = mat3(hx, y, cross(hx, y));
			p = h + f * p;
			n = f * n;
		} else if (part == 2) limb(sr, at(first, 4), at(first, 5), t, m[2], p, n);
		else if (part == 3) limb(sl, at(first, 6), at(first, 7), t, m[2], p, n);
		else if (part == 4) limb(hip + m[0] * 0.12, at(first, 8), at(first, 9), t, m[2], p, n);
		else if (part == 5) limb(hip - m[0] * 0.12, at(first, 10), at(first, 11), t, m[2], p, n);
		else if (part == 6 || part == 7) {
			int k = part == 6 ? 8 : 10;
			vec3 f = at(first, k + 1);
			vec3 y = normalize(at(first, k) - f + m[2] * 0.15);
			if (MODEL_MATRIX[1].y < 0.5) y = normalize(mix(vec3(0.0, 1.0, 0.0), y, 0.35));
			vec3 fz = normalize(m[2] - y * dot(m[2], y));
			mat3 b = mat3(cross(y, fz), y, fz);
			p = f + b * p;
			n = b * n;
		} else if (part == 8) {
			vec3 h = at(first, 5);
			vec3 fz = normalize(at(first, 12) - h);
			vec3 fx = normalize(cross(m[1] + m[2] * 0.3, fz) + vec3(1e-4, 0.0, 0.0));
			mat3 b = mat3(fx, cross(fz, fx), fz);
			p = h + b * p;
			n = b * n;
		} else if (part == 10) {
			p = hip + m * (p * carry + vec3(0.0, 0.3, -0.2) * (1.0 - carry));
			n = m * n;
		} else {
			p = at(first, part == 24 ? 5 : 7) + m * p;
			n = m * n;
		}
	} else if (part < 18) {
		vec3 rump = at(first, 13), wr = at(first, 14), wl = at(first, 15), head = at(first, 16);
		mat3 m = trunk(rump, wr, wl);
		vec3 with = (wr + wl) * 0.5;
		if (part == 11) {
			p = rump + m * p;
			n = m * n;
		} else if (part == 12) limb(with - m[2] * 0.05, mix(with, head, 0.5) + m[1] * 0.08, head, t, m[2], p, n);
		else if (part == 13) {
			vec3 z = normalize(m[2] - (head - with) * 0.35);
			vec3 x = normalize(cross(m[1], z));
			mat3 b = mat3(x, cross(z, x), z);
			p = head + b * p;
			n = b * n;
		} else {
			int k = part - 14;
			vec3 hip = k == 0 ? wr : (k == 1 ? wl : rump + m[0] * (k == 2 ? 0.2 : -0.2));
			limb(hip, at(first, 17 + k), at(first, 21 + k), t, m[2], p, n);
		}
	} else if (part < 21) {
		vec3 back = at(first, 25);
		mat3 m = trunk(back, at(first, 26), at(first, 27));
		if (part == 19) {
			float a = MODEL_MATRIX[0].y / 0.45;
			float s = sin(a), c = cos(a);
			vec2 q = vec2(p.y, p.z - t);
			p.yz = vec2(q.x * c - q.y * s - 0.37, t + q.x * s + q.y * c);
			n.yz = vec2(n.y * c - n.z * s, n.y * s + n.z * c);
		}
		p = back + m * p;
		if (part == 20) {
			vec3 mid = back + m * vec3(0.0, 0.1, 0.8);
			vec3 load = at(first, 28);
			float up = dot(p - mid, m[1]);
			p = mid + (p - mid) * carry + (load - mid - m[1] * 0.6) * clamp(up, 0.0, 1.0) * carry * 1.6;
		}
		n = m * n;
	} else {
		vec3 a = at(first, 0), b = at(first, 1);
		if (part == 21) {
			vec3 y = normalize(b - a);
			vec3 x = normalize(cross(y, vec3(0.0, 0.0, 1.0)));
			mat3 m = mat3(x, y, cross(x, y));
			p = a + m * p;
			n = m * n;
		} else {
			int i = int(t + 0.5), row = int(VERTEX.y + 0.5) * 5;
			p = at(first, 2 + row + i);
			vec3 along = at(first, 2 + row + min(i + 1, 4)) - at(first, 2 + row + max(i - 1, 0));
			vec3 down = at(first, 7 + i) - at(first, 2 + i);
			n = normalize(cross(along, down)) * VERTEX.x;
		}
	}
	VERTEX = (VIEW_MATRIX * vec4(p, 1.0)).xyz;
	NORMAL = normalize((VIEW_MATRIX * vec4(n, 0.0)).xyz);
	vec3 col = mix(COLOR.rgb, INSTANCE_CUSTOM.rgb, COLOR.a);
	col *= 0.94 + 0.12 * fract(seed * 7.0);
	// The dead lose some of their colour, so that a battle stays readable.
	if (MODEL_MATRIX[1].y > 0.5) col = mix(col, vec3(dot(col, vec3(0.33))), 0.35) * 0.85;
	paint = pow(col, vec3(2.2));
}

void fragment() {
	ALBEDO = paint;
	ROUGHNESS = 0.8;
	// Light catches the edge and keeps small figures apart from the ground.
	float edge = 1.0 - clamp(dot(NORMAL, VIEW), 0.0, 1.0);
	EMISSION = paint * edge * edge * 0.35;
}
