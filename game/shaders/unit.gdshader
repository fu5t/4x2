shader_type spatial;
// Soldiers, workers and wagons too far away for a physical body (see rig.gdshader for the near ones).
// The instance matrix does not hold a transform but raw values, see draw() in client/src/lib.rs:
//   [0] facing x, facing z, metres travelled   [1] action, cooldown, seed
//   [2] carrying, speed, seconds since death   [3] position
render_mode skip_vertex_transform, diffuse_lambert_wrap, specular_disabled;

varying vec3 paint;

vec3 turn_x(vec3 p, float a) {
	float s = sin(a), c = cos(a);
	return vec3(p.x, p.y * c - p.z * s, p.y * s + p.z * c);
}

void vertex() {
	vec2 face = MODEL_MATRIX[0].xy;
	float act = MODEL_MATRIX[1].x;
	float seed = MODEL_MATRIX[1].z;
	float dead = MODEL_MATRIX[2].z;
	vec3 p = VERTEX;
	vec3 n = NORMAL;
	if (int(UV.x + 0.5) == 5) p = mix(vec3(0.0, UV.y, UV2.x), p, MODEL_MATRIX[2].x);
	float go = clamp(MODEL_MATRIX[2].y * 0.6, 0.0, 1.0) * step(dead, 0.0);
	float phase = MODEL_MATRIX[0].z * 4.0 + seed * 6.28;
	// Waddle from foot to foot, and lunge with a blow.
	p.x += sin(phase) * 0.07 * p.y * go;
	p.z += (0.05 * go + (act > 0.0 && act < 9.0 ? 0.25 : 0.0)) * p.y;
	p.y += abs(cos(phase)) * 0.08 * go;
	if (dead > 0.0) {
		float t = min(dead * 2.6, 1.0);
		float fall = (seed > 0.5 ? 1.0 : -1.0) * 1.5 * t * t;
		if (INSTANCE_CUSTOM.a > 1.5) {
			// Horses and wagons roll onto their side.
			p = turn_x(p.zyx, fall).zyx;
			n = turn_x(n.zyx, fall).zyx;
		} else {
			p = turn_x(p, fall);
			n = turn_x(n, fall);
		}
		p.y += 0.2 * t + sin(t * 3.14) * 0.3;
	}
	mat3 rot = mat3(vec3(face.y, 0.0, -face.x), vec3(0.0, 1.0, 0.0), vec3(face.x, 0.0, face.y));
	VERTEX = (VIEW_MATRIX * vec4(rot * p + MODEL_MATRIX[3].xyz, 1.0)).xyz;
	NORMAL = normalize((VIEW_MATRIX * vec4(rot * n, 0.0)).xyz);
	vec3 col = mix(COLOR.rgb, INSTANCE_CUSTOM.rgb, COLOR.a);
	if (dead > 0.0) col = mix(col, vec3(dot(col, vec3(0.33))), 0.35) * 0.85;
	paint = pow(col, vec3(2.2));
}

void fragment() {
	ALBEDO = paint;
	ROUGHNESS = 0.8;
}
