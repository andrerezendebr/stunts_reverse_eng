//! Original DOS dashboard over the driver camera.
use eframe::egui;
use stunts_rs::{dashboard::Dashboard, drivetrain, grip, prototype::World};
pub struct Cockpit {
    data: Dashboard,
    texture: Option<egui::TextureHandle>,
    state: Option<(u16, u16, u8, i16)>,
}
impl Cockpit {
    pub fn load(root: &std::path::Path, car: &str) -> Result<Self, String> {
        Ok(Self {
            data: Dashboard::load(root, car)?,
            texture: None,
            state: None,
        })
    }
    pub fn paint(&mut self, ui: &egui::Ui, rect: egui::Rect, world: &World) {
        let state = (
            world.state.word(drivetrain::SPEED2),
            world.state.word(0x22),
            world.state.0[0xbe],
            world.state.word(grip::STEERING) as i16,
        );
        if self.state != Some(state) {
            let rgba = self.data.rgba(state.0, state.1, state.2, state.3);
            let image = egui::ColorImage::from_rgba_unmultiplied([320, 200], &rgba);
            if let Some(texture) = self.texture.as_mut() {
                texture.set(image, egui::TextureOptions::NEAREST);
            } else {
                self.texture = Some(ui.ctx().load_texture(
                    "Original DOS cockpit",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            self.state = Some(state);
        }
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
    }
}
