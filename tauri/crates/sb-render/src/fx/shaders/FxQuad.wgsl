// The six vec4 rows of a normal instance plus a second six for extra layers,
// node directions or the other endpoint of a segment.
struct Quad {
    @builtin(position) clip: vec4f,
    @location(0) uv: vec2f,
    @location(1) color: vec4f,
    @location(2) frame: vec3f,
    @location(3) layer1: vec4f,
    @location(4) layer2: vec4f,
    @location(5) layer3: vec4f,
    @location(6) color1: vec4f,
    @location(7) color2: vec4f,
    @location(8) color3: vec4f,
    @location(9) @interpolate(flat) material: u32,
}

fn turnAxis(v: vec3f, axis: vec3f, angle: f32) -> vec3f {
    let c = cos(angle);
    return v * c + cross(axis, v) * sin(angle) + axis * dot(axis, v) * (1.0 - c);
}

fn turn(v: vec2f, angle: f32) -> vec2f {
    let c = cos(angle);
    let s = sin(angle);
    return vec2f(c * v.x - s * v.y, s * v.x + c * v.y);
}

@vertex
fn vs_main(@builtin(instance_index) index: u32, @location(0) corner: vec2f) -> Quad {
    let base = index * 12u;
    let center = particle(base);
    let size = particle(base + 1u);
    let color = particle(base + 2u);
    let angles = particle(base + 3u);
    let nodeRight = particle(base + 10u).xyz;
    let nodeUp = particle(base + 11u).xyz;
    let id = particles[base + 1u].w;
    let material = fxMaterials[id];
    let orientation = material.params.w;
    let thresholds = unpack2x16unorm(particles[base + 3u].z);
    let view = sceneparam.view;
    let vp = sceneparam.projection * view;
    let cameraRight = vec3f(view[0].x, view[1].x, view[2].x);
    let cameraUp = vec3f(view[0].y, view[1].y, view[2].y);

    var out: Quad;
    out.material = id;
    out.uv = vec2f(corner.x + 0.5, 0.5 - corner.y);
    out.color = color;
    out.frame = vec3f(size.z, thresholds);
    out.layer1 = particle(base + 4u);
    out.layer2 = vec4f(0.0, 0.0, 1.0, 1.0);
    out.layer3 = out.layer2;
    out.color1 = vec4f(1.0);
    out.color2 = out.color1;
    out.color3 = out.color1;

    if orientation == 100u {
        let end = corner.x > 0.0;
        let point = select(center.xyz, nodeRight, end);
        let across = select(particle(base + 5u).xyz, particle(base + 6u).xyz, end);
        out.clip = vp * vec4f(point + across * (corner.y * 2.0), 1.0);
        out.color = select(color, particle(base + 7u), end);
        return out;
    }

    if orientation == 101u {
        let source = vp * vec4f(center.xyz, 1.0);
        out.frame.x = 0.0;
        if source.w <= 1e-4 {
            out.clip = vec4f(0.0, 0.0, -1.0, 1.0);
            out.color = vec4f(0.0);
            out.layer3 = vec4f(0.0, 0.0, -1.0, 0.0);
            return out;
        }
        let point = center.xyz + cameraRight * (corner.x * size.x) + cameraUp * (corner.y * size.y);
        let clip = vp * vec4f(point, 1.0);
        let ndc = source.xy / source.w;
        let reflectMode = u32(angles.y + 0.5);
        let reflected = select(select(ndc, vec2f(-ndc.x, ndc.y), reflectMode == 2u), -ndc, reflectMode == 1u);
        out.clip = vec4f(clip.xy + (reflected - ndc) * angles.x * clip.w, clip.zw);
        let perMeter = abs(sceneparam.projection[1].y) / source.w;
        if angles.w > 0.0 {
            let aspect = abs(sceneparam.projection[1].y) / max(abs(sceneparam.projection[0].x), 1e-6);
            let distance = length(vec2f(ndc.x * aspect, ndc.y));
            out.color.a *= saturate(1.0 - distance / max(angles.w * perMeter, 1e-6));
        }
        let onScreen = all(abs(ndc) <= vec2f(1.0));
        // WebGPU depth textures have their origin at the upper left.
        out.layer3 = vec4f(ndc * vec2f(0.5, -0.5) + 0.5,
                           select(-1.0, source.z / source.w, onScreen), particle(base + 6u).x * perMeter * 0.25);
        return out;
    }

    let toEye = select(sceneparam.eye.xyz - center.xyz, SceneViewDirection(center.xyz), SceneIsOrthographic());
    let horizontal = vec3f(1.0, 0.0, 0.0);
    let vertical = vec3f(0.0, 1.0, 0.0);
    var right = cameraRight;
    var up = cameraUp;
    switch orientation {
        case 0u, 3u: { right = horizontal; up = vertical; }
        case 5u: { right = vec3f(0.0, 0.0, 1.0); up = vertical; }
        case 2u: { right = nodeRight; up = nodeUp; }
        case 4u, 7u: {
            up = select(nodeUp, vertical, orientation == 4u);
            let level = toEye - up * dot(toEye, up);
            if dot(level, level) > 1e-8 { right = normalize(cross(up, level)); }
        }
        case 6u: {
            let front = select(-cameraUp, normalize(toEye), dot(toEye, toEye) > 1e-8);
            let worldUp = select(horizontal, vertical, abs(front.y) < 0.999);
            right = normalize(cross(worldUp, front));
            up = cross(front, right);
        }
        default: {}
    }
    let rotateFirst = (material.params.z & 16u) != 0u;
    let delta = select(turn(corner * size.xy, center.w), turn(corner, center.w) * size.xy, rotateFirst);
    var offset = right * delta.x + up * delta.y;
    if orientation != 1u && orientation != 6u {
        offset = turnAxis(offset, normalize(up), angles.y);
        offset = turnAxis(offset, normalize(right), angles.x);
    }
    var world = center.xyz + offset;
    if angles.w != 0.0 && dot(toEye, toEye) > 1e-8 {
        world += normalize(toEye) * angles.w;
    }
    out.clip = vp * vec4f(world, 1.0);
    out.layer2 = particle(base + 5u);
    out.layer3 = particle(base + 6u);
    out.color1 = particle(base + 7u);
    out.color2 = particle(base + 8u);
    out.color3 = particle(base + 9u);
    return out;
}
