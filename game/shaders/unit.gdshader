shader_type spatial;
// Soldiers, workers and wagons too far away for a physical body (see rig.gdshader for the near ones).
// The instance matrix does not hold a transform but raw values, see draw() in client/src/lib.rs:
//   [0] facing x, facing z   [1] lean x, lean z, seed   [2] carrying, unused, seconds since death   [3] position
// The lean comes from the springy stick in client/src/rig.rs.
render_mode skip_vertex_transform, diffuse_lambert_wrap, specular_disabled;

varying vec3 paint;

vec3 turn_x(vec3 p, float a) {
	float s = sin(a), c = cos(a);
	return vec3(p.x, p.y * c - p.z * s, p.y * s + p.z * c);
}

void vertex() {
	vec2 face = MODEL_MATRIX[0].xy;
	float seed = MODEL_MATRIX[1].z;
	float dead = MODEL_MATRIX[2].z;
	vec3 p = VERTEX;
	vec3 n = NORMAL;
	if (int(UV.x + 0.5) == 5) p = mix(vec3(0.0, UV.y, UV2.x), p, MODEL_MATRIX[2].x);
	if (dead > 0.0) {
		// A stick that topples: slowly at first, then ever faster.
		float fall = min(0.12 * exp(min(3.8 * dead, 9.0)), 1.5);
		float t = fall / 1.5;
		fall *= seed > 0.5 ? 1.0 : -1.0;
		if (INSTANCE_CUSTOM.a > 1.5) {
			// Horses and wagons roll onto their side.
			p = turn_x(p.zyx, fall).zyx;
			n = turn_x(n.zyx, fall).zyx;
		} else {
			p = turn_x(p, fall);
			n = turn_x(n, fall);
		}
		p.y += 0.2 * t;
	}
	mat3 rot = mat3(vec3(face.y, 0.0, -face.x), vec3(0.0, 1.0, 0.0), vec3(face.x, 0.0, face.y));
	vec3 w = rot * p + MODEL_MATRIX[3].xyz;
	w.xz += MODEL_MATRIX[1].xy * step(dead, 0.0) * p.y * p.y / 2.6;
	VERTEX = (VIEW_MATRIX * vec4(w, 1.0)).xyz;
	NORMAL = normalize((VIEW_MATRIX * vec4(rot * n, 0.0)).xyz);
	vec3 col = mix(COLOR.rgb, INSTANCE_CUSTOM.rgb, COLOR.a);
	if (dead > 0.0) col = mix(col, vec3(dot(col, vec3(0.33))), 0.35) * 0.85;
	paint = pow(col, vec3(2.2));
}

void fragment() {
	ALBEDO = paint;
	ROUGHNESS = 0.8;
}
