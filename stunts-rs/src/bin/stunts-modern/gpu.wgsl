struct Uniforms {
    view_projection: mat4x4<f32>,
    model: mat4x4<f32>,
    lighting: vec4<f32>,
    inverse_view_projection: mat4x4<f32>,
    atmosphere: vec4<f32>,
};
@group(0) @binding(0) var<uniform> uniforms: Uniforms;
fn sun_direction() -> vec3<f32> {
    let angle = (uniforms.atmosphere.x - 6.0) * 0.2617994;
    return normalize(vec3(cos(angle), sin(angle), 0.35));
}
fn daylight() -> f32 { return smoothstep(-0.18, 0.22, sun_direction().y); }
fn haze_color() -> vec3<f32> {
    let twilight = 1.0 - smoothstep(0.0, 0.4, abs(sun_direction().y));
    return mix(vec3(0.025, 0.035, 0.075), vec3(0.66, 0.79, 0.87), daylight())
        + twilight * vec3(0.27, 0.06, 0.01);
}
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) distance: f32,
    @location(3) world: vec3<f32>,
    @location(4) @interpolate(flat) material: f32,
    @location(5) uv: vec2<f32>,
};
@vertex fn vertex_main(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) color: vec3<f32>, @location(3) material: f32, @location(4) uv: vec2<f32>) -> VertexOutput {
    var output: VertexOutput;
    output.position = uniforms.view_projection * uniforms.model * vec4(position, 1.0);
    output.color = color;
    output.world = (uniforms.model * vec4(position, 1.0)).xyz;
    output.material = material;
    output.uv = uv;
    output.normal = (uniforms.model * vec4(normal, 0.0)).xyz;
    output.distance = output.position.w;
    return output;
}
@fragment fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let diffuse = abs(dot(normalize(input.normal), sun_direction()));
    let brightness = mix(1.0, 0.45 + 0.55 * diffuse, uniforms.lighting.x);
    let light = mix(vec3(0.28, 0.33, 0.46), vec3(1.0, 0.98, 0.92), daylight());
    let morning_mist = exp(-pow((uniforms.atmosphere.x - 6.0) / 2.0, 2.0));
    let fog = 1.0 - exp(-max(input.distance, 0.0) * mix(0.00035, 0.0012, morning_mist));
    let p = input.world;
    let footprint = max(length(dpdx(p)), length(dpdy(p)));
    let detail = 1.0 - smoothstep(0.02, 0.10, footprint);
    var color = input.color;
    var emission = vec3(0.0);
    if input.material > 3.5 && input.material < 4.5 {
        // Alpha-tested leaf sprays: gaps remain transparent and depth sorting is unnecessary.
        var edge = 100.0;
        var vein = 0.0;
        for (var i = 0; i < 6; i = i + 1) {
            for (var side = -1; side <= 1; side = side + 2) {
                let sign = f32(side);
                let center = vec2(sign * 0.29, -0.73 + f32(i) * 0.29);
                let d = input.uv - center;
                let q = vec2(d.x * 0.86 + d.y * sign * 0.51, -d.x * sign * 0.51 + d.y * 0.86);
                let ellipse = length(q / vec2(0.31, 0.15));
                if ellipse < edge { edge = ellipse; vein = abs(q.y); }
            }
        }
        let stem = abs(input.uv.x) < 0.014 && abs(input.uv.y) < 0.94;
        if edge > 1.0 && !stem { discard; }
        color *= 0.85 + 0.20 * (1.0 - min(edge, 1.0));
        color += vec3(0.025,0.04,0.008) * (1.0 - smoothstep(0.003,0.012,vein));
    }
    if input.material > 0.5 && input.material < 1.5 {
        let patches = noise(p.xz * 0.18) * 0.6 + noise(p.xz * 0.9) * 0.4;
        let blades = noise(p.xz * vec2(24.0, 5.0));
        let grain = mix(0.5, noise(p.xz * 65.0), 1.0 - smoothstep(0.006, 0.025, footprint));
        color *= 0.76 + patches * 0.43;
        color += detail * ((blades - 0.5) * vec3(0.12, 0.18, 0.065) + (grain - 0.5) * vec3(0.045));
        color = mix(color, color * vec3(1.08, 0.97, 0.75), patches * 0.3);
    } else if input.material > 1.5 && input.material < 2.5 {
        // Blend projection planes to avoid stretched detail on sloping foliage faces.
        let weights = abs(normalize(input.normal));
        let sum = weights.x + weights.y + weights.z;
        let clumps = (noise(p.yz * 2.4) * weights.x + noise(p.xz * 2.4) * weights.y
            + noise(p.xy * 2.4) * weights.z) / sum;
        let leaves = (noise(p.yz * 16.0) * weights.x + noise(p.xz * 16.0) * weights.y
            + noise(p.xy * 16.0) * weights.z) / sum;
        color *= 0.65 + clumps * 0.7;
        color += (leaves - 0.5) * detail * vec3(0.10, 0.18, 0.045);
    } else if input.material > 2.5 && input.material < 3.5 {
        let grain = noise(vec2((p.x + p.z) * 18.0, p.y * 1.4));
        let cracks = smoothstep(0.55, 0.8, grain);
        color *= 0.78 + grain * 0.4 - cracks * detail * 0.28;
    }
    if input.material > 5.5 && input.material < 6.5 {
        let patches = noise(p.xz * 0.35);
        let grain = mix(0.5, noise(p.xz * 45.0), 1.0 - smoothstep(0.01, 0.06, footprint));
        let aggregate = mix(0.5, noise(p.xz * 11.0), 1.0 - smoothstep(0.04, 0.22, footprint));
        let cracks = (1.0 - smoothstep(0.006,0.022,abs(noise(p.xz*0.7)-0.5)))
            * (1.0 - smoothstep(0.06,0.4,footprint));
        color *= 0.88 + patches*0.18 + (aggregate-0.5)*0.16 + (grain-0.5)*0.20 - cracks*0.10;
    } else if input.material > 6.5 && input.material < 7.5 {
        let n = abs(normalize(input.normal));
        let horizontal = select(p.z,p.x,n.z>n.x);
        let uv = vec2(horizontal, p.y);
        let mortar_width = max(footprint*0.7,0.018);
        let row = floor(p.y/0.28);
        let brick_uv = fract(vec2((horizontal+select(0.0,0.34,i32(row)%2==0))/0.68,p.y/0.28));
        let seam = min(min(brick_uv.x,1.0-brick_uv.x)*0.68,min(brick_uv.y,1.0-brick_uv.y)*0.28);
        let mortar = 1.0-smoothstep(0.012,0.012+mortar_width,seam);
        let brick = noise(floor(vec2((horizontal+select(0.0,0.34,i32(row)%2==0))/0.68,row)));
        color = mix(color*(0.82+brick*0.25),vec3(0.39,0.37,0.33),mortar*0.38);
        color *= 0.94+noise(uv*7.0)*0.12;
        let window_uv = fract(uv/vec2(3.2,2.8));
        let edge = min(min(window_uv.x-0.22,0.78-window_uv.x)*3.2,min(window_uv.y-0.28,0.82-window_uv.y)*2.8);
        let window = smoothstep(0.0,max(footprint,0.025),edge)*smoothstep(1.2,1.7,p.y);
        let pane = mix(vec3(0.06,0.105,0.15),vec3(0.22,0.34,0.43),noise(uv*0.4));
        let frame = 1.0-smoothstep(0.035,0.035+max(footprint,0.015),edge);
        color = mix(color,mix(pane,vec3(0.40,0.42,0.43),frame),window);
        let lit = step(0.48,hash(floor(uv/vec2(3.2,2.8))));
        emission = window*(1.0-frame)*lit*(1.0-daylight())*vec3(0.65,0.40,0.14);
    } else if input.material > 7.5 && input.material < 8.5 {
        let uv = p.xz;
        let seam = min(fract(uv.x/0.8)*0.8,fract(uv.y/0.45)*0.45);
        let joint = 1.0-smoothstep(0.018,0.018+max(footprint,0.02),seam);
        color *= 0.82+noise(uv*3.0)*0.23-joint*0.13;
    }
    return vec4(mix(color * brightness * light + emission, haze_color(), fog), 1.0);
}
struct SkyOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};
@vertex fn sky_vertex(@builtin(vertex_index) index: u32) -> SkyOutput {
    var output: SkyOutput;
    let uv = vec2(f32((index << 1u) & 2u), f32(index & 2u));
    output.ndc = uv * 2.0 - 1.0;
    output.position = vec4(output.ndc, 1.0, 1.0);
    return output;
}
fn hash(p: vec2<f32>) -> f32 {
    let cell = vec2<i32>(floor(p));
    var h = bitcast<u32>(cell.x) * 1597334677u ^ bitcast<u32>(cell.y) * 3812015801u;
    h = (h ^ (h >> 16u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    return f32(h & 16777215u) / 16777216.0;
}
fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(cell), hash(cell + vec2(1.0, 0.0)), u.x),
        mix(hash(cell + vec2(0.0, 1.0)), hash(cell + vec2(1.0)), u.x), u.y);
}
fn cloud_noise(p: vec2<f32>) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.03) * 0.28 + noise(p * 4.07) * 0.12 + noise(p * 8.11) * 0.05;
}
@fragment fn sky_fragment(input: SkyOutput) -> @location(0) vec4<f32> {
    let near_h = uniforms.inverse_view_projection * vec4(input.ndc, 0.0, 1.0);
    let far_h = uniforms.inverse_view_projection * vec4(input.ndc, 1.0, 1.0);
    let ray = normalize(far_h.xyz / far_h.w - near_h.xyz / near_h.w);
    let day = daylight();
    let sun = sun_direction();
    let twilight = 1.0 - smoothstep(0.0, 0.4, abs(sun.y));
    let zenith = mix(vec3(0.006, 0.012, 0.035), vec3(0.17, 0.43, 0.76), day);
    var color = mix(haze_color(), zenith, pow(max(ray.y, 0.0), 0.55));
    let sun_dot = max(dot(ray, sun), 0.0);
    color += vec3(1.0, 0.38, 0.10) * pow(sun_dot, 12.0) * twilight * 0.5;
    color += vec3(1.0, 0.86, 0.57) * smoothstep(0.9994, 0.9998, sun_dot) * day;
    color += vec3(0.65, 0.73, 0.9) * smoothstep(0.9995, 0.99985, dot(ray, -sun)) * (1.0 - day);
    let star_cell = floor(vec2(atan2(ray.z, ray.x), asin(ray.y)) * 350.0);
    let star = pow(hash(star_cell), 180.0) * (1.0 - day) * smoothstep(0.05, 0.3, ray.y);
    color += vec3(star * 0.65);
    if ray.y > 0.005 {
        let wind = vec2(uniforms.atmosphere.y * 0.002, uniforms.atmosphere.y * 0.0007);
        let p = ray.xz / max(ray.y, 0.045) * 0.65 + wind;
        // Broader cloud cover around dawn, lighter scattered clouds at midday.
        let cover = 0.49 + 0.06 * sin((uniforms.atmosphere.x - 9.0) * 0.2617994);
        let density = smoothstep(cover, cover + 0.18, cloud_noise(p));
        let cloud = mix(vec3(0.07, 0.085, 0.14), vec3(0.94, 0.95, 0.97), day)
            + twilight * vec3(0.23, 0.08, 0.015);
        color = mix(color, cloud, density * smoothstep(0.03, 0.25, ray.y) * 0.93);
    }
    return vec4(color, 1.0);
}
