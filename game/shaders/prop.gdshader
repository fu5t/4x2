shader_type spatial;
// Buildings, trees, banners and heaps. Vertex colour alpha is the share of instance colour.
render_mode diffuse_lambert, specular_disabled;

varying vec3 paint;

void vertex() {
	vec3 at = MODEL_MATRIX[3].xyz;
	if (UV.x > 8.5) {
		float t = TIME * 5.0 - VERTEX.z * 3.5 + at.x;
		VERTEX.x += sin(t) * 0.16 * VERTEX.z;
		VERTEX.y -= VERTEX.z * 0.06;
	}
	if (INSTANCE_CUSTOM.a > 1.5) {
		VERTEX.xz += vec2(sin(TIME * 1.3 + at.x * 0.3), cos(TIME * 1.1 + at.z * 0.3)) * 0.012 * VERTEX.y * VERTEX.y * 0.4;
	}
	paint = pow(mix(COLOR.rgb, INSTANCE_CUSTOM.rgb, COLOR.a), vec3(2.2));
}

void fragment() {
	ALBEDO = paint;
	ROUGHNESS = 1.0;
}
