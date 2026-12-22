shader_type spatial;
// Buildings, trees, plants, banners and heaps. Vertex colour alpha is the share of instance colour.
// Instance alpha says what it is: 1 a solid thing, 2 a tree, 3 grass.
render_mode diffuse_lambert_wrap, specular_disabled;

varying vec3 paint;
varying flat float hidden;

uniform vec3 focus = vec3(0.0); // what the camera looks at
uniform vec3 eye = vec3(0.0, 9999.0, 0.0);

void vertex() {
	vec3 at = MODEL_MATRIX[3].xyz;
	if (UV.x > 8.5) {
		float t = TIME * 5.0 - VERTEX.z * 3.5 + at.x;
		VERTEX.x += sin(t) * 0.16 * VERTEX.z;
		VERTEX.y -= VERTEX.z * 0.06;
	}
	// Whatever stands between the camera and what it looks at becomes see-through.
	hidden = 0.0;
	vec3 mid = at + vec3(0.0, 3.0, 0.0);
	float reach = distance(focus, eye);
	if (INSTANCE_CUSTOM.a < 2.5 && reach < 160.0) {
		float t = clamp(dot(mid - eye, focus - eye) / max(reach * reach, 1.0), 0.0, 0.8);
		float off = distance(mid, mix(eye, focus, t));
		// What stands at the place itself is what the player wants to see.
		float apart = smoothstep(0.22, 0.32, distance(mid, focus) / min(reach, 45.0));
		float near = max(min(reach, 40.0) * 0.48, 7.0);
		hidden = max((1.0 - smoothstep(4.0, 6.5, off)) * apart, 1.0 - smoothstep(near, near + 2.5, distance(mid, eye)));
	}
	// A trace of a building tells that it is there. A tree ducks into the ground instead: dots over the view look dirty.
	if (INSTANCE_CUSTOM.a > 1.5) {
		VERTEX *= 1.0 - smoothstep(0.1, 0.5, hidden);
		hidden = 0.0;
	}
	hidden *= 0.85;
	paint = mix(COLOR.rgb, INSTANCE_CUSTOM.rgb, COLOR.a);
	if (INSTANCE_CUSTOM.a > 2.5) {
		float y = VERTEX.y * 3.0;
		paint *= 0.80 + 0.35 * y;
		VERTEX.x += sin(TIME * 2.2 + at.x * 0.4 + at.z * 0.2) * 0.05 * y * y;
	} else if (INSTANCE_CUSTOM.a > 1.5) {
		VERTEX.xz += vec2(sin(TIME * 1.3 + at.x * 0.3), cos(TIME * 1.1 + at.z * 0.3)) * 0.006 * VERTEX.y * VERTEX.y;
	}
	paint = pow(paint, vec3(2.2));
}

void fragment() {
	if (hidden > 0.0 && !IN_SHADOW_PASS) {
		// A regular screen of holes; the figure behind stays easy to read.
		vec2 c = mod(floor(FRAGCOORD.xy), 4.0);
		float grid = fract((c.x + c.y * 2.5) * 0.3125 + 0.03);
		if (grid < hidden) discard;
	}
	ALBEDO = paint;
	ROUGHNESS = 0.8;
}
