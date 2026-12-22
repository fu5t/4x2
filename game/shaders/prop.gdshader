shader_type spatial;
// Buildings, trees, plants, banners and heaps. Vertex colour alpha is the share of instance colour.
// Instance alpha says what it is: 1 a solid thing, 2 a tree, 3 grass.
render_mode diffuse_lambert_wrap, specular_disabled;

varying vec3 paint;

void vertex() {
	vec3 at = MODEL_MATRIX[3].xyz;
	if (UV.x > 8.5) {
		float t = TIME * 5.0 - VERTEX.z * 3.5 + at.x;
		VERTEX.x += sin(t) * 0.16 * VERTEX.z;
		VERTEX.y -= VERTEX.z * 0.06;
	}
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
	ALBEDO = paint;
	ROUGHNESS = 0.8;
}
