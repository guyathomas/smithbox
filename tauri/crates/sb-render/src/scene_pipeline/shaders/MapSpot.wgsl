// Map lights shared by the surface and volumetric lighting passes.
struct mapLight {
    light: sceneLight,
    // rgb: the colour of the highlights, a: their intensity
    specular: vec4<f32>,
    // Of a cone that isn't round, xyz: its horizontal axis, w: the tangent of its horizontal outer angle. Else 0.
    shape: vec4<f32>,
}

// How much of a spot light reaches a point, which is `toPoint` away from it. A round cone fades from its inner to its outer angle.
// One that is wider one way than the other is an ellipse: what is across the axis is divided by the tangent of each way's outer angle,
// so that the edge is at 1 all around, and it fades from the inner angle's share of that.
fn MapSpotCone(light: mapLight, toPoint: vec3<f32>) -> f32 {
    let axis = normalize(light.light.directionType.xyz);
    if light.shape.w <= 0.0 {
        return smoothstep(light.light.spot.y, light.light.spot.x, dot(normalize(toPoint), axis));
    }
    let along = dot(toPoint, axis);
    if along <= 0.0 {
        return 0.0;
    }
    let cosOuter = max(light.light.spot.y, 1e-3);
    let cosInner = max(light.light.spot.x, 1e-3);
    let tanVertical = max(sqrt(max(1.0 - cosOuter * cosOuter, 0.0)) / cosOuter, 1e-4);
    let tanInner = sqrt(max(1.0 - cosInner * cosInner, 0.0)) / cosInner;
    let horizontal = light.shape.xyz;
    let vertical = cross(axis, horizontal);
    let across = vec2<f32>(dot(toPoint, horizontal) / light.shape.w, dot(toPoint, vertical) / tanVertical) / along;
    return 1.0 - smoothstep(min(tanInner / tanVertical, 0.999), 1.0, length(across));
}
