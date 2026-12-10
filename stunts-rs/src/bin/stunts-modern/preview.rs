//! Detailed overhead map, rasterized once when the selected track changes.
use eframe::egui;
use stunts_rs::{prototype::TILE, scene::Scene};

pub fn image(scene: &Scene) -> egui::ColorImage {
    const SIZE: usize = 1024;
    let mut image = egui::ColorImage::filled([SIZE, SIZE], egui::Color32::from_rgb(73, 129, 71));
    let mut depth = vec![f32::NEG_INFINITY; SIZE * SIZE];
    let scale = SIZE as f32 / (30.0 * TILE);
    for triangle in &scene.triangles {
        let p = triangle.points.map(|p| [p[0] * scale, p[2] * scale, p[1]]);
        let edge = |a: [f32; 3], b: [f32; 3], x: f32, y: f32| {
            (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
        };
        let area = edge(p[0], p[1], p[2][0], p[2][1]);
        if area.abs() < 0.0001 {
            continue;
        }
        let bounds = |axis: usize| {
            let lo = p.iter().map(|v| v[axis]).fold(f32::INFINITY, f32::min);
            let hi = p.iter().map(|v| v[axis]).fold(f32::NEG_INFINITY, f32::max);
            (
                lo.floor().clamp(0.0, SIZE as f32) as usize,
                hi.ceil().clamp(0.0, SIZE as f32) as usize,
            )
        };
        let (x0, x1) = bounds(0);
        let (y0, y1) = bounds(1);
        let color = egui::Color32::from_rgb(
            (triangle.color >> 16) as u8,
            (triangle.color >> 8) as u8,
            triangle.color as u8,
        );
        for y in y0..y1 {
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let a = edge(p[1], p[2], px, py) / area;
                let b = edge(p[2], p[0], px, py) / area;
                let c = 1.0 - a - b;
                if a < -0.00001 || b < -0.00001 || c < -0.00001 {
                    continue;
                }
                let height = a * p[0][2] + b * p[1][2] + c * p[2][2];
                let index = y * SIZE + x;
                if height >= depth[index] {
                    depth[index] = height;
                    image.pixels[index] = color;
                }
            }
        }
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_track_preview_contains_detailed_geometry() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        let bytes = std::fs::read(root.join("HELL5.TRK")).unwrap();
        let track = stunts_rs::track::Track::parse(&bytes).unwrap();
        let scene = Scene::load(&root, &track).unwrap();
        let image = image(&scene);
        assert_eq!(image.size, [1024, 1024]);
        let colors: std::collections::HashSet<_> =
            image.pixels.iter().map(|p| p.to_array()).collect();
        assert!(
            colors.len() > 8,
            "Preview should retain original model colors"
        );
        // Detailed geometry must vary within individual map cells.
        assert!(image.pixels.chunks(1024).any(|row| row
            .windows(2)
            .enumerate()
            .any(|(x, pair)| x % 34 > 2 && x % 34 < 30 && pair[0] != pair[1])));
    }
}
