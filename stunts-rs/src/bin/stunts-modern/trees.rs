//! Deterministic GPU-only tree replacement: tapered branches and cutout leaf sprays.
use super::{triangle, Vec3, Vertex};
struct Random(u32);
impl Random {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.0 >> 8) as f32 / 16777216.0
    }
}
fn branch(vertices: &mut Vec<Vertex>, a: Vec3, b: Vec3, r0: f32, r1: f32) {
    let axis = (b - a).normalize();
    let u = axis
        .cross(if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z })
        .normalize();
    let v = axis.cross(u);
    for i in 0..9 {
        let angle = i as f32 * std::f32::consts::TAU / 9.0;
        let next = (i + 1) as f32 * std::f32::consts::TAU / 9.0;
        let p = u * angle.cos() + v * angle.sin();
        let q = u * next.cos() + v * next.sin();
        let start = vertices.len();
        triangle(
            vertices,
            [
                (a + p * r0).to_array(),
                (b + p * r1).to_array(),
                (b + q * r1).to_array(),
            ],
            0x79533a,
        );
        triangle(
            vertices,
            [
                (a + p * r0).to_array(),
                (b + q * r1).to_array(),
                (a + q * r0).to_array(),
            ],
            0x79533a,
        );
        for vertex in &mut vertices[start..] {
            vertex.material = 3.0;
        }
    }
}
fn spray(vertices: &mut Vec<Vertex>, center: Vec3, size: f32, random: &mut Random) {
    for _ in 0..7 {
        let angle = random.next() * std::f32::consts::TAU;
        let normal = Vec3::new(angle.cos(), random.next() * 1.6 - 0.8, angle.sin()).normalize();
        let u = normal.cross(Vec3::Y).normalize();
        let v = normal.cross(u);
        let center = center
            + Vec3::new(
                random.next() - 0.5,
                random.next() - 0.5,
                random.next() - 0.5,
            ) * size;
        let tint = random.next();
        let color = [0.16 + tint * 0.08, 0.32 + tint * 0.14, 0.065 + tint * 0.045];
        let uv = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        for index in [0, 1, 2, 0, 2, 3] {
            let [x, y] = uv[index];
            vertices.push(Vertex {
                position: (center + u * x * size * 0.62 + v * y * size).to_array(),
                normal: normal.to_array(),
                color,
                material: 4.0,
                uv: uv[index],
            });
        }
    }
}
pub(super) fn append(vertices: &mut Vec<Vertex>, origin: Vec3) {
    let mut random = Random(origin.x.to_bits().wrapping_mul(31) ^ origin.z.to_bits() ^ 0x915a83b7);
    let height = 14.5 + random.next() * 3.0;
    let lean = Vec3::new(
        (random.next() - 0.5) * 0.7,
        0.0,
        (random.next() - 0.5) * 0.7,
    );
    let trunk = |t: f32| origin + Vec3::Y * height * t + lean * t * t;
    for i in 0..7 {
        let a = i as f32 / 7.0;
        let b = (i + 1) as f32 / 7.0;
        branch(
            vertices,
            trunk(a),
            trunk(b),
            0.48 * (1.0 - a) + 0.04,
            0.48 * (1.0 - b) + 0.04,
        );
    }
    // Buttress roots ground the trunk; the canopy has irregular, overlapping branch tiers.
    for i in 0..5 {
        let a = i as f32 * std::f32::consts::TAU / 5.0;
        branch(
            vertices,
            origin + Vec3::new(a.cos() * 0.95, 0.045, a.sin() * 0.95),
            trunk(0.075),
            0.09,
            0.18,
        );
    }
    for i in 0..16 {
        let t = 0.38 + i as f32 * 0.035;
        let angle = i as f32 * 2.39996 + random.next() * 0.7;
        let reach = (1.0 - (t - 0.58).abs()) * (3.2 + random.next() * 1.1);
        let dir = Vec3::new(angle.cos(), 0.0, angle.sin());
        let start = trunk(t);
        let fork = start + dir * reach * 0.65 + Vec3::Y * (1.1 + random.next());
        branch(vertices, start, fork, 0.11 * (1.0 - t) + 0.035, 0.035);
        for j in 0..3 {
            let a = angle + (j as f32 - 1.0) * 0.65;
            let end = fork + Vec3::new(a.cos() * 1.3, 0.5 + random.next() * 0.9, a.sin() * 1.3);
            branch(vertices, fork, end, 0.035, 0.009);
            spray(vertices, end, 1.0 + random.next() * 0.38, &mut random);
        }
    }
    spray(vertices, trunk(0.98), 1.5, &mut random);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_geometry_is_finite_repeatable_and_varies_by_location() {
        let mut a = vec![];
        let mut b = vec![];
        let mut c = vec![];
        let origin = Vec3::new(930.0, 0.0, 990.0);
        append(&mut a, origin);
        append(&mut b, origin);
        append(&mut c, origin + Vec3::X * 60.0);
        assert!(a.len() > 3000 && a.len() < 20000);
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.position, b.position);
            assert!(a.position.iter().chain(&a.normal).all(|x| x.is_finite()));
            let relative = Vec3::from_array(a.position) - origin;
            assert!(
                relative.x.abs() < 8.0
                    && relative.z.abs() < 8.0
                    && relative.y >= -0.1
                    && relative.y < 22.0
            );
        }
        assert_ne!(a[0].position[1], c[0].position[1]);
        assert!(a.iter().any(|v| v.material == 4.0));
        assert!(a.iter().any(|v| v.material == 3.0));
    }
}
