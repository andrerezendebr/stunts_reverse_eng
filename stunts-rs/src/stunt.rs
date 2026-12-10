//! Smooth road patches and local frames for the experimental stunt solver.
pub(crate) type V3 = [f32; 3];
pub(crate) fn add(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] + b[i])
}
pub(crate) fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(crate) fn mul(a: V3, s: f32) -> V3 {
    a.map(|x| x * s)
}
pub(crate) fn dot(a: V3, b: V3) -> f32 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
pub(crate) fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub(crate) fn unit(a: V3) -> V3 {
    mul(a, 1.0 / dot(a, a).sqrt().max(1e-8))
}
pub(crate) fn tangent(a: V3, up: V3) -> V3 {
    unit(sub(a, mul(up, dot(a, up))))
}

/// Barycentric coordinates of the closest point, including edges and vertices.
pub(crate) fn closest(p: V3, t: [V3; 3]) -> ([f32; 3], V3) {
    let [a, b, c] = t;
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    let weights = if d1 <= 0.0 && d2 <= 0.0 {
        [1.0, 0.0, 0.0]
    } else {
        let bp = sub(p, b);
        let d3 = dot(ab, bp);
        let d4 = dot(ac, bp);
        if d3 >= 0.0 && d4 <= d3 {
            [0.0, 1.0, 0.0]
        } else {
            let vc = d1 * d4 - d3 * d2;
            if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
                let v = d1 / (d1 - d3);
                [1.0 - v, v, 0.0]
            } else {
                let cp = sub(p, c);
                let d5 = dot(ab, cp);
                let d6 = dot(ac, cp);
                if d6 >= 0.0 && d5 <= d6 {
                    [0.0, 0.0, 1.0]
                } else {
                    let vb = d5 * d2 - d1 * d6;
                    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                        let w = d2 / (d2 - d6);
                        [1.0 - w, 0.0, w]
                    } else {
                        let va = d3 * d6 - d5 * d4;
                        if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
                            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
                            [0.0, 1.0 - w, w]
                        } else {
                            let total = va + vb + vc;
                            if total.abs() < 1e-12 {
                                [1.0, 0.0, 0.0]
                            } else {
                                [va / total, vb / total, vc / total]
                            }
                        }
                    }
                }
            }
        }
    };
    (weights, blend(t, weights))
}
pub(crate) fn blend(values: [V3; 3], weights: [f32; 3]) -> V3 {
    std::array::from_fn(|i| (0..3).map(|j| values[j][i] * weights[j]).sum())
}

/// Phong tessellation: interpolate projections onto the three tangent planes.
/// Shared edges have identical samples on both sides, avoiding collision cracks.
pub(crate) fn patch(points: [V3; 3], normals: [V3; 3], w: [f32; 3]) -> V3 {
    let p = blend(points, w);
    let projected =
        std::array::from_fn(|i| sub(p, mul(normals[i], dot(sub(p, points[i]), normals[i]))));
    blend(projected, w)
}
