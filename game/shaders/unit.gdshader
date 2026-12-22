shader_type spatial;
// Soldiers, workers and wagons. The instance matrix does not hold a transform but raw values,
// see draw() in client/src/lib.rs:
//   [0] facing x, facing z, metres travelled   [1] action, cooldown, seed
//   [2] carrying, speed, seconds since death   [3] position
render_mode skip_vertex_transform, diffuse_lambert, specular_disabled;

varying vec3 paint;

vec3 turn_x(vec3 p, float a, vec2 pivot) {
	float s = sin(a), c = cos(a);
	vec2 q = p.yz - pivot;
	return vec3(p.x, pivot.x + q.x * c - q.y * s, pivot.y + q.x * s + q.y * c);
}

void vertex() {
	vec2 face = MODEL_MATRIX[0].xy;
	float odo = MODEL_MATRIX[0].z;
	float act = MODEL_MATRIX[1].x;
	float seed = MODEL_MATRIX[1].z;
	float carry = MODEL_MATRIX[2].x;
	float speed = MODEL_MATRIX[2].y;
	float dead = MODEL_MATRIX[2].z;
	int part = int(UV.x + 0.5);
	vec2 pivot = vec2(UV.y, UV2.x);

	vec3 p = VERTEX;
	vec3 n = NORMAL;
	float go = clamp(speed * 0.6, 0.0, 1.0) * step(dead, 0.0);
	float phase = odo * 2.3 + seed * 6.28;
	float a = 0.0;
	if (part == 1) a = sin(phase) * 0.65 * go;
	else if (part == 2) a = -sin(phase) * 0.65 * go;
	else if (part == 3) {
		a = sin(phase) * 0.3 * go;
		if (act > 8.0) a = 0.9 - 0.8 * sin(TIME * 5.0 + seed * 6.28);
		else if (act > 0.0) a = 1.5 * sin(act / 5.0 * 3.14);
	}
	else if (part == 4) a = -sin(phase) * 0.2 * go;
	else if (part == 8) a = odo / 0.45;
	else if (part == 5) p = mix(vec3(0.0, pivot.x, pivot.y), p, carry);
	if (a != 0.0) {
		p = turn_x(p, a, pivot);
		n = turn_x(n, a, vec2(0.0));
	}
	p.y += abs(sin(phase)) * 0.05 * go;
	if (dead > 0.0) {
		// Thrown on the back or the face, then at rest.
		float t = min(dead * 2.6, 1.0);
		float fall = (seed > 0.5 ? 1.0 : -1.0) * 1.5 * t * t;
		if (INSTANCE_CUSTOM.a > 1.5) {
			// Horses and wagons roll onto their side.
			p.xyz = turn_x(p.zyx, fall, vec2(0.3, 0.0)).zyx;
			n.xyz = turn_x(n.zyx, fall, vec2(0.0)).zyx;
		} else {
			p = turn_x(p, fall, vec2(0.1, 0.0));
			n = turn_x(n, fall, vec2(0.0));
		}
		p.y += 0.12 * t + sin(t * 3.14) * 0.3;
	}
	mat3 rot = mat3(vec3(face.y, 0.0, -face.x), vec3(0.0, 1.0, 0.0), vec3(face.x, 0.0, face.y));
	float size = 0.94 + seed * 0.12;
	vec3 w = rot * (p * size) + MODEL_MATRIX[3].xyz;
	VERTEX = (VIEW_MATRIX * vec4(w, 1.0)).xyz;
	NORMAL = normalize((VIEW_MATRIX * vec4(rot * n, 0.0)).xyz);
	vec3 col = mix(COLOR.rgb, INSTANCE_CUSTOM.rgb, COLOR.a);
	col *= 0.9 + 0.2 * fract(seed * 7.0);
	if (dead > 0.0) col *= 0.7;
	paint = pow(col, vec3(2.2));
}

void fragment() {
	ALBEDO = paint;
	ROUGHNESS = 1.0;
}
