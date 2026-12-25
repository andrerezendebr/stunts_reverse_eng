//! Experimental world simulation. These floating-point equations are new code,
//! not a reverse-engineered replacement for DOS update_player_state.
use crate::{
    car::Car,
    drivetrain::{self, State},
    grip,
    scene::{self, Contact, Scene},
    simulation,
    track::Track,
};

pub const TILE: f32 = 60.0;
use crate::stunt as v;

#[derive(Clone, Copy)]
struct StuntFrame {
    forward: [f32; 3],
    up: [f32; 3],
    airborne: Option<[f32; 3]>,
}
pub const STEP: f32 = 0.05;

/// Keyboard travel maps proportionally to curvature. Racing-speed grip follows
/// each car's original relative grip rating; these world units remain provisional.
fn steering_curvature(command: f32, speed: f32, grip: f32) -> f32 {
    let minimum_radius = 2.7 / 0.48_f32.tan();
    command.clamp(-1.0, 1.0) / (minimum_radius + speed * speed / grip)
}

fn keyboard_steering(angle: i16, input: u8) -> i16 {
    let target: i16 = match (input >> 2) & 3 {
        1 => 240,
        2 => -240,
        _ => 0,
    };
    let rate = if target == 0 {
        80
    } else if angle.signum() != target.signum() && angle != 0 {
        96
    } else {
        48
    };
    angle + (target - angle).clamp(-rate, rate)
}

/// Integrate a constant-curvature arc, including the straight-line limit.
fn horizontal_motion(heading: f32, distance: f32, curvature: f32) -> ([f32; 2], f32) {
    let turn = distance * curvature;
    let half = turn * 0.5;
    let sinc = if half.abs() < 0.001 {
        1.0 - half * half / 6.0
    } else {
        half.sin() / half
    };
    let chord = distance * sinc;
    let middle = heading + half;
    (
        [middle.sin() * chord, -middle.cos() * chord],
        heading + turn,
    )
}

pub struct World {
    pub state: State,
    pub position: [f32; 3],
    pub heading: f32,
    pub pitch: f32,
    pub roll: f32,
    pub compression: [f32; 4],
    pub contacts: usize,
    pub collisions: u32,
    pub top_speed: u16,
    /// Ground travel for visual wheel rotation; advances only with simulation.
    pub wheel_travel: f32,
    vertical_speed: f32,
    spawn: [f32; 3],
    spawn_heading: f32,
    stunt_frame: Option<StuntFrame>,
    lateral_grip: f32,
}

impl World {
    pub fn new(car: &Car<'_>, track: &Track<'_>) -> Result<Self, String> {
        let mut spawn = [TILE * 15.5, 0.7, TILE * 15.5];
        let mut heading = 0.0;
        'find_start: for y in 0..30 {
            for x in 0..30 {
                if let Some(angle) = scene::start_heading(track.element(x, y).unwrap()) {
                    spawn = [(x as f32 + 0.5) * TILE, 0.7, (y as f32 + 0.5) * TILE];
                    heading = angle;
                    break 'find_start;
                }
            }
        }
        Ok(Self {
            state: simulation::initial_state(car, 1)?,
            position: spawn,
            heading,
            pitch: 0.0,
            roll: 0.0,
            compression: [0.0; 4],
            contacts: 4,
            collisions: 0,
            top_speed: 0,
            wheel_travel: 0.0,
            vertical_speed: 0.0,
            spawn,
            spawn_heading: heading,
            stunt_frame: None,
            lateral_grip: (car.grip() as f32 / 600.0 * 30.0).clamp(16.0, 30.0),
        })
    }

    pub fn reset(&mut self, car: &Car<'_>) -> Result<(), String> {
        self.state = simulation::initial_state(car, 1)?;
        self.position = self.spawn;
        self.wheel_travel = 0.0;
        self.heading = self.spawn_heading;
        self.vertical_speed = 0.0;
        self.pitch = 0.0;
        self.roll = 0.0;
        self.compression = [0.0; 4];
        self.contacts = 4;
        self.stunt_frame = None;
        Ok(())
    }

    /// Adjust the saved start height to the loaded original track geometry.
    pub fn place_on_scene(&mut self, scene: &Scene) {
        self.spawn[1] = scene
            .contact(self.spawn[0], self.spawn[2], f32::INFINITY)
            .height
            + 0.7;
        self.position = self.spawn;
    }

    /// Flat-plane fallback retained for control and solver regression tests.
    pub fn tick(&mut self, car: &Car<'_>, track: &Track<'_>, input: u8) -> Result<(), String> {
        self.step(car, track, None, input)
    }

    /// Experimental contacts against original scene triangles, not DOS planes.
    pub fn tick_scene(
        &mut self,
        car: &Car<'_>,
        track: &Track<'_>,
        scene: &Scene,
        input: u8,
    ) -> Result<(), String> {
        self.step(car, track, Some(scene), input)
    }

    fn step(
        &mut self,
        car: &Car<'_>,
        track: &Track<'_>,
        scene: Option<&Scene>,
        input: u8,
    ) -> Result<(), String> {
        let x = (self.position[0] / TILE).clamp(0.0, 29.0) as usize;
        let z = (self.position[2] / TILE).clamp(0.0, 29.0) as usize;
        for i in 0..4 {
            if self.stunt_frame.is_none() {
                let (_, hit) = self.wheel_contact(i, scene);
                self.state.0[grip::SURFACES + i] = hit.surface;
            }
        }
        // Keep verified grip map indices in bounds. DOS positions use a tile
        // index in the high byte of each 32-bit horizontal coordinate.
        self.state.0[2] = x as u8;
        self.state.0[10] = z as u8;
        let mut elements = [0; 900];
        for row in 0..30 {
            for col in 0..30 {
                elements[row * 30 + col] = track.element(col, row).unwrap();
            }
        }
        let steering = keyboard_steering(self.state.word(grip::STEERING) as i16, input);
        simulation::control_tick(
            &mut self.state,
            car,
            input,
            20,
            &elements,
            &mut self.top_speed,
        )?;
        // The standalone DOS kernels retain their verified timing. The playable
        // prototype uses a short keyboard ramp and prompt return to centre.
        self.state.set_word(grip::STEERING, steering as u16);
        // Speed-to-world scaling and bicycle steering are provisional, not
        // recovered DOS unit conversions. Wheelbase is expressed in metres.
        let speed = self.state.word(drivetrain::SPEED2) as f32 / 256.0 * 0.44704;
        let steer = self.state.word(grip::STEERING) as i16 as f32 / 240.0;
        if let Some(scene) = scene {
            if self.advance_stunt(scene, speed, steer) {
                return Ok(());
            }
        }
        let curvature = if self.contacts > 0 {
            steering_curvature(steer, speed, self.lateral_grip)
        } else {
            0.0
        };
        let (displacement, heading) = horizontal_motion(self.heading, speed * STEP, curvature);
        self.heading = heading;
        let previous_position = self.position;
        self.position[0] += displacement[0];
        self.position[2] += displacement[1];
        if scene.is_some_and(|s| s.obstructed(previous_position, self.position)) {
            self.position = previous_position;
            self.collisions += 1;
            self.state.set_word(drivetrain::SPEED2, 0);
            self.state.set_word(drivetrain::SPEED, 0);
        }

        // Four independent spring/damper contacts support the body. Pitch and
        // roll follow load transfer; they do not implement original rigid-body physics.
        self.contacts = 0;
        let mut front_contacts = 0;
        let mut rear_contacts = 0;
        let mut heights = [0.0; 4];
        let mut force = -9.81;
        for i in 0..4 {
            let front = if i < 2 { -1.3 } else { 1.3 };
            let side = if i % 2 == 0 { -0.75 } else { 0.75 };
            let (_, hit) = self.wheel_contact(i, scene);
            heights[i] = hit.height;
            let height =
                self.position[1] + self.pitch.sin() * front + self.roll.sin() * side - hit.height;
            self.compression[i] = (0.8 - height).clamp(0.0, 0.6);
            if self.compression[i] > 0.0 {
                self.contacts += 1;
                if i < 2 {
                    front_contacts += 1;
                } else {
                    rear_contacts += 1;
                }
                force += (95.0 * self.compression[i] - 6.0 * self.vertical_speed).max(0.0) / 4.0;
            }
        }
        self.vertical_speed += force * STEP;
        self.position[1] += self.vertical_speed * STEP;
        let floor = heights.iter().copied().fold(0.0, f32::max) + 0.25;
        if self.position[1] < floor {
            self.position[1] = floor;
            self.vertical_speed = self.vertical_speed.max(0.0);
        }
        let ground_pitch = ((heights[2] + heights[3] - heights[0] - heights[1]) / 5.2).atan();
        let ground_roll = ((heights[1] + heights[3] - heights[0] - heights[2]) / 3.0).atan();
        if self.contacts > 0 {
            let cornering = speed * speed * curvature;
            self.roll += (ground_roll - cornering / self.lateral_grip * 0.025 - self.roll) * 0.15;
            self.pitch += ((ground_pitch
                + if input & 2 != 0 {
                    0.035
                } else if input & 1 != 0 {
                    -0.02
                } else {
                    0.0
                })
                - self.pitch)
                * 0.12;
        }
        self.state.0[0xbf] = front_contacts;
        self.state.0[0xc0] = rear_contacts;
        self.state.0[0xc1] = self.contacts as u8;

        // Swept endpoint clamping is sufficient for the enclosing axis-aligned
        // boundary, independently of the experimental scene mesh sweep above.
        let edge = 30.0 * TILE - 1.5;
        let before = [self.position[0], self.position[2]];
        self.position[0] = self.position[0].clamp(1.5, edge);
        self.position[2] = self.position[2].clamp(1.5, edge);
        if before != [self.position[0], self.position[2]] {
            self.collisions += 1;
            self.state.set_word(drivetrain::SPEED2, 0);
            self.state.set_word(drivetrain::SPEED, 0);
        }
        self.wheel_travel += (self.position[0] - previous_position[0])
            .hypot(self.position[2] - previous_position[2]);
        Ok(())
    }

    /// Full local frame used by the renderer while riding or leaving a stunt.
    pub fn road_frame(&self) -> Option<([f32; 3], [f32; 3])> {
        self.stunt_frame.map(|f| (f.forward, f.up))
    }

    /// Lateral acceleration of the actual prototype path, in m/s². Raw DOS
    /// grip-demand flags use different units and don't describe this solver's slip.
    pub fn cornering_acceleration(&self) -> f32 {
        if self.contacts == 0 {
            return 0.0;
        }
        let speed = self.state.word(drivetrain::SPEED2) as f32 / 256.0 * 0.44704;
        let steer = self.state.word(grip::STEERING) as i16 as f32 / 240.0;
        speed * speed * steering_curvature(steer, speed, self.lateral_grip)
    }

    pub fn cornering_load(&self) -> f32 {
        self.cornering_acceleration().abs() / self.lateral_grip
    }

    /// Road-wheel angle corresponding to the trajectory, for visual steering.
    pub fn front_wheel_angle(&self) -> f32 {
        let speed = self.state.word(drivetrain::SPEED2) as f32 / 256.0 * 0.44704;
        let steer = self.state.word(grip::STEERING) as i16 as f32 / 240.0;
        (2.7 * steering_curvature(steer, speed, self.lateral_grip)).atan()
    }

    fn advance_stunt(&mut self, scene: &Scene, mut speed: f32, steer: f32) -> bool {
        let mut frame = self.stunt_frame.unwrap_or(StuntFrame {
            forward: [self.heading.sin(), 0.0, -self.heading.cos()],
            up: [0.0, 1.0, 0.0],
            airborne: None,
        });
        if self.stunt_frame.is_none() {
            let foot = v::sub(self.position, v::mul(frame.up, 0.7));
            if !scene
                .road_contact(foot, frame.up, frame.forward, 0.6)
                .is_some_and(|h| h.stunt)
            {
                return false;
            }
        }
        let start = self.position;
        // At most 25 cm per contact query, including at high speed. The DOS
        // drivetrain still runs once per 50 ms; only world contacts substep.
        let steps = ((speed * STEP / 0.25).ceil() as usize).clamp(5, 128);
        let dt = STEP / steps as f32;
        let mut surface = 1;
        let mut exit = false;
        for _ in 0..steps {
            let previous = self.position;
            if let Some(mut velocity) = frame.airborne {
                velocity[1] -= 9.81 * dt;
                self.position = v::add(self.position, v::mul(velocity, dt));
                let foot = v::sub(self.position, v::mul(frame.up, 0.7));
                if let Some(hit) = scene.road_contact(foot, [0.0, 1.0, 0.0], velocity, 0.3) {
                    if v::dot(velocity, hit.normal) < 0.0
                        && v::dot(v::sub(self.position, hit.point), hit.normal) > 0.2
                    {
                        self.position = v::add(hit.point, v::mul(hit.normal, 0.7));
                        if v::dot(frame.up, hit.normal) < 0.3 {
                            self.collisions += 1;
                            speed = 0.0;
                            exit = true;
                        } else {
                            speed = v::dot(velocity, velocity).sqrt();
                        }
                        frame.forward = v::tangent(frame.forward, hit.normal);
                        frame.up = hit.normal;
                        frame.airborne = None;
                    } else {
                        frame.airborne = Some(velocity);
                    }
                } else {
                    frame.airborne = Some(velocity);
                }
            } else {
                if let Some(tangent) = scene.corkscrew_tangent(self.position, frame.forward) {
                    frame.forward = v::tangent(tangent, frame.up);
                }
                let angle = speed * steering_curvature(steer, speed, self.lateral_grip) * dt;
                let right = v::unit(v::cross(frame.forward, frame.up));
                frame.forward = v::unit(v::add(
                    v::mul(frame.forward, angle.cos()),
                    v::mul(right, angle.sin()),
                ));
                let predicted = v::add(self.position, v::mul(frame.forward, speed * dt));
                let foot = v::sub(predicted, v::mul(frame.up, 0.7));
                if let Some(hit) = scene.road_contact(foot, frame.up, frame.forward, 0.8) {
                    let forward = v::tangent(frame.forward, hit.normal);
                    let curvature = v::dot(v::sub(forward, frame.forward), hit.normal)
                        / (speed * dt).max(0.001);
                    // Contact can push the car, never pull it onto an inverted road.
                    let support = speed * speed * curvature + 9.81 * hit.normal[1];
                    if support < -0.5 {
                        frame.airborne = Some(v::mul(frame.forward, speed));
                        self.position = predicted;
                    } else {
                        self.position = v::add(hit.point, v::mul(hit.normal, 0.7));
                        frame.forward = forward;
                        frame.up = hit.normal;
                        speed = (speed - 9.81 * forward[1] * dt).max(0.0);
                        surface = hit.surface;
                        exit = !hit.stunt && frame.up[1] > 0.98;
                    }
                } else {
                    self.position = predicted;
                    frame.airborne = Some(v::mul(frame.forward, speed));
                }
            }
            if scene.stunt_obstructed(
                previous,
                self.position,
                frame.forward,
                frame.up,
                frame.airborne.is_none(),
            ) {
                self.position = previous;
                self.collisions += 1;
                speed = 0.0;
                if frame.airborne.is_some() {
                    frame.airborne = Some([0.0; 3]);
                }
                break;
            }
            let travel = v::sub(self.position, previous);
            self.wheel_travel += v::dot(travel, travel).sqrt();
        }
        let edge = 30.0 * TILE - 1.5;
        for axis in [0, 2] {
            if !(1.5..=edge).contains(&self.position[axis]) {
                self.position[axis] = self.position[axis].clamp(1.5, edge);
                speed = 0.0;
                self.collisions += 1;
            }
        }
        self.heading = frame.forward[0].atan2(-frame.forward[2]);
        self.pitch = -frame.forward[1].clamp(-1.0, 1.0).asin();
        self.roll = 0.0;
        self.vertical_speed = frame
            .airborne
            .map_or((self.position[1] - start[1]) / STEP, |v| v[1]);
        self.contacts = if frame.airborne.is_some() { 0 } else { 4 };
        self.compression = [if self.contacts == 0 { 0.0 } else { 0.1 }; 4];
        self.state.0[grip::SURFACES..grip::SURFACES + 4].fill(surface);
        self.state.0[0xbf] = (self.contacts / 2) as u8;
        self.state.0[0xc0] = (self.contacts / 2) as u8;
        self.state.0[0xc1] = self.contacts as u8;
        let raw = (speed / 0.44704 * 256.0)
            .round()
            .clamp(0.0, u16::MAX as f32) as u16;
        self.state.set_word(drivetrain::SPEED, raw);
        self.state.set_word(drivetrain::SPEED2, raw);
        self.stunt_frame = if exit && frame.airborne.is_none() {
            None
        } else {
            Some(frame)
        };
        true
    }

    fn wheel_contact(&self, index: usize, scene: Option<&Scene>) -> ([f32; 2], Contact) {
        let front = if index < 2 { -1.3 } else { 1.3 };
        let side = if index % 2 == 0 { -0.75 } else { 0.75 };
        let x = self.position[0] + side * self.heading.cos() - front * self.heading.sin();
        let z = self.position[2] + side * self.heading.sin() + front * self.heading.cos();
        // Reach grows with one tick of travel so fast cars can follow a slope
        // instead of slipping underneath it. A distant bridge remains excluded.
        let reach = 0.85 + self.state.word(drivetrain::SPEED2) as f32 / 256.0 * 0.44704 * STEP;
        let hit = scene
            .map(|s| s.contact(x, z, self.position[1] + reach))
            .unwrap_or(Contact {
                height: 0.0,
                surface: 0,
            });
        ([x, z], hit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_loop_and_corkscrew_complete_inverted_traversals_without_collisions() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        for id in (1..215).filter(|&id| {
            matches!(
                scene::shape_id(scene::object(id).unwrap().shape).as_ref(),
                Some(b"loop" | b"vcor")
            )
        }) {
            for direction in [-1.0, 1.0] {
                let meta = scene::object(id).unwrap();
                let is_loop = scene::shape_id(meta.shape) == Some(*b"loop");
                let rotation = crate::matrix::rotation_y(meta.angle);
                let x =
                    crate::matrix::transform(&rotation, &[1024, 0, 0]).map(|x| x as f32 / 1024.0);
                let z =
                    crate::matrix::transform(&rotation, &[0, 0, 1024]).map(|x| x as f32 / 1024.0);
                let origin = [
                    (15.0 + if meta.multi & 2 != 0 { 1.0 } else { 0.5 }) * TILE,
                    0.7,
                    (15.0 + if meta.multi & 1 != 0 { 0.0 } else { 0.5 }) * TILE,
                ];
                let offset = if is_loop {
                    [-12.0 * direction, 0.0, -direction]
                } else {
                    [0.0, 0.0, -58.0 * direction]
                };
                let position = v::add(origin, v::add(v::mul(x, offset[0]), v::mul(z, offset[2])));
                let forward = v::mul(z, direction);
                let heading = forward[0].atan2(-forward[2]);
                let mut bytes = [0; 1802];
                bytes[15 * 30 + 15] = id;
                let track = Track::parse(&bytes).unwrap();
                let scene = Scene::load(&root, &track).unwrap();
                let mut world = World::new(&car, &track).unwrap();
                world.position = position;
                world.heading = heading;
                let raw = (45.0 / 0.44704 * 256.0) as u16;
                world.state.set_word(drivetrain::SPEED, raw);
                world.state.set_word(drivetrain::SPEED2, raw);
                let mut inverted = false;
                let mut completed = false;
                let mut high = 0.0_f32;
                for _ in 0..220 {
                    world.tick_scene(&car, &track, &scene, 1).unwrap();
                    assert_eq!(world.collisions, 0, "piece {id:x} at {:?}", world.position);
                    high = high.max(world.position[1]);
                    if let Some(frame) = world.stunt_frame {
                        inverted |= frame.up[1] < -0.9;
                    }
                    if inverted && world.stunt_frame.is_none() && world.position[1] < 1.0 {
                        completed = true;
                        break;
                    }
                }
                assert!(inverted && completed,"piece {id:x}: inverted={inverted}, completed={completed}, high={high}, end={:?}",world.position);
                assert!(high > if is_loop { 50.0 } else { 12.0 });
                assert_eq!(world.contacts, 4);
            }
        }
    }
    #[test]
    fn centered_approach_climbs_the_loop_instead_of_taking_the_floor_under_it() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        let mut bytes = [0; 1802];
        bytes[15 * 30 + 15] = 0x40;
        let track = Track::parse(&bytes).unwrap();
        let scene = Scene::load(&root, &track).unwrap();
        let mut world = World::new(&car, &track).unwrap();
        world.position = [930.0, 0.7, 842.0];
        world.heading = std::f32::consts::PI;
        let raw = (45.0 / 0.44704 * 256.0) as u16;
        world.state.set_word(drivetrain::SPEED, raw);
        world.state.set_word(drivetrain::SPEED2, raw);
        let mut inverted = false;
        for _ in 0..220 {
            world.tick_scene(&car, &track, &scene, 1).unwrap();
            assert_eq!(
                world.collisions, 0,
                "centered entry hit at {:?}",
                world.position
            );
            inverted |= world.stunt_frame.is_some_and(|f| f.up[1] < -0.9);
            if inverted && world.stunt_frame.is_none() {
                break;
            }
        }
        assert!(inverted, "car stayed below the loop: {:?}", world.position);
    }

    #[test]
    fn airborne_car_stops_before_crossing_an_original_loop_face() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        let mut bytes = [0; 1802];
        bytes[15 * 30 + 15] = 0x40;
        let track = Track::parse(&bytes).unwrap();
        let scene = Scene::load(&root, &track).unwrap();
        let face = scene
            .triangles
            .iter()
            .find(|t| {
                let n = v::unit(v::cross(
                    v::sub(t.points[1], t.points[0]),
                    v::sub(t.points[2], t.points[0]),
                ));
                t.solid
                    && t.surface != 0
                    && n[1].abs() < 0.1
                    && t.points.iter().all(|p| p[1] > 15.0)
            })
            .unwrap();
        let center = v::mul(
            v::add(face.points[0], v::add(face.points[1], face.points[2])),
            1.0 / 3.0,
        );
        let normal = v::unit(v::cross(
            v::sub(face.points[1], face.points[0]),
            v::sub(face.points[2], face.points[0]),
        ));
        let mut world = World::new(&car, &track).unwrap();
        world.position = v::add(center, v::mul(normal, 3.0));
        world.stunt_frame = Some(StuntFrame {
            forward: v::tangent(v::mul(normal, -1.0), [0.0, 1.0, 0.0]),
            up: [0.0, 1.0, 0.0],
            airborne: Some(v::mul(normal, -80.0)),
        });
        assert!(world.advance_stunt(&scene, 80.0, 0.0));
        assert!(world.collisions > 0);
        assert!(
            v::dot(v::sub(world.position, center), normal) > 0.1,
            "car crossed loop face: {:?}",
            world.position
        );
        assert_eq!(world.state.word(drivetrain::SPEED2), 0);
    }

    #[test]
    fn slow_car_loses_contact_at_the_top_of_a_loop() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        let mut bytes = [0; 1802];
        bytes[15 * 30 + 15] = 0x40;
        let track = Track::parse(&bytes).unwrap();
        let scene = Scene::load(&root, &track).unwrap();
        let mut world = World::new(&car, &track).unwrap();
        world.position = [930.0, 975.0 * scene::SCALE - 0.7, 900.0];
        world.stunt_frame = Some(StuntFrame {
            forward: [0.0, 0.0, -1.0],
            up: [0.0, -1.0, 0.0],
            airborne: None,
        });
        let height = world.position[1];
        for _ in 0..10 {
            assert!(world.advance_stunt(&scene, 5.0, 0.0));
        }
        assert_eq!(world.contacts, 0);
        assert!(world.stunt_frame.unwrap().airborne.is_some());
        assert!(world.position[1] < height - 0.5);
    }

    #[test]
    fn steering_stays_precise_at_speed_and_is_symmetric() {
        for speed in [5.0, 20.0, 45.0, 100.0] {
            let curvature = steering_curvature(1.0, speed, 30.0);
            assert!(speed * speed * curvature < 30.0);
            assert!(speed * STEP * curvature < 0.065);
            assert_eq!(steering_curvature(-1.0, speed, 30.0), -curvature);
            assert_eq!(steering_curvature(0.0, speed, 30.0), 0.0);
        }
        // Parking-speed manoeuvrability remains close to the bicycle model.
        assert!((steering_curvature(1.0, 1.0, 30.0) / (0.48_f32.tan() / 2.7) - 1.0).abs() < 0.02);
    }

    #[test]
    fn small_steering_inputs_stay_proportional_at_road_speed() {
        for speed in [0.0, 5.0, 20.0, 45.0] {
            let full = steering_curvature(1.0, speed, 30.0);
            let small = steering_curvature(0.1, speed, 30.0);
            let double = steering_curvature(0.2, speed, 30.0);
            assert!((small / full - 0.1).abs() < 0.00001);
            assert!((double / small - 2.0).abs() < 0.00001);
        }
        assert_eq!(
            steering_curvature(1.0, 0.0, 30.0),
            1.0 / (2.7 / 0.48_f32.tan())
        );
    }

    #[test]
    fn race_speed_quarter_turn_fits_a_track_tile_and_release_stops_turning() {
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        let bytes = [0; 1802];
        let track = Track::parse(&bytes).unwrap();
        let mut world = World::new(&car, &track).unwrap();
        world.position = [900.0, 0.7, 900.0];
        world.heading = 0.0;
        let speed = 50 * 256;
        world.state.set_word(drivetrain::SPEED, speed);
        world.state.set_word(drivetrain::SPEED2, speed);
        let mut completed = false;
        for _ in 0..40 {
            world.tick(&car, &track, 8).unwrap();
            assert!((world.position[0] - 900.0).abs() < 35.0);
            assert!((world.position[2] - 900.0).abs() < 35.0);
            if world.heading <= -std::f32::consts::FRAC_PI_2 {
                completed = true;
                break;
            }
        }
        assert!(
            completed,
            "quarter turn was too wide or slow: {:?}, {}",
            world.position, world.heading
        );
        for _ in 0..3 {
            world.tick(&car, &track, 0).unwrap();
        }
        assert_eq!(world.state.word(grip::STEERING), 0);
        let heading = world.heading;
        for _ in 0..8 {
            world.tick(&car, &track, 0).unwrap();
        }
        assert_eq!(
            world.heading, heading,
            "car must not keep turning after release"
        );
        assert_eq!(world.collisions, 0);
    }

    #[test]
    fn curved_motion_is_independent_of_step_size() {
        for curvature in [0.0, 0.000001, 0.15, -0.15] {
            let (whole, end) = horizontal_motion(0.7, 10.0, curvature);
            let mut position = [0.0; 2];
            let mut heading = 0.7;
            for _ in 0..100 {
                let (delta, next) = horizontal_motion(heading, 0.1, curvature);
                position[0] += delta[0];
                position[1] += delta[1];
                heading = next;
            }
            assert!((position[0] - whole[0]).abs() < 0.0001);
            assert!((position[1] - whole[1]).abs() < 0.0001);
            assert!((heading - end).abs() < 0.00001);
        }
    }

    #[test]
    fn suspension_follows_an_original_inclined_road_at_speed() {
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        let mut bytes = [0u8; 1802];
        bytes[15 * 30 + 15] = 4;
        bytes[901 + (29 - 15) * 30 + 15] = 7;
        let track = Track::parse(&bytes).unwrap();
        let scene = Scene::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos"),
            &track,
        )
        .unwrap();
        let mut world = World::new(&car, &track).unwrap();
        world.position = [15.5 * TILE, 0.0, 15.0 * TILE + 10.0];
        world.position[1] = scene
            .contact(world.position[0], world.position[2], 100.0)
            .height
            + 0.7;
        world.heading = std::f32::consts::PI;
        world.state.set_word(drivetrain::SPEED2, 20000);
        world.state.set_word(drivetrain::SPEED, 20000);
        let height = world.position[1];
        for _ in 0..18 {
            world.tick_scene(&car, &track, &scene, 1).unwrap();
        }
        assert!(
            world.position[1] > height + 8.0,
            "position {:?}, start height {height}",
            world.position
        );
        assert!(world.pitch < 0.0);
        assert_eq!(world.collisions, 0);
    }
    #[test]
    fn original_straight_track_has_no_spurious_walls_and_start_direction_is_preserved() {
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        let mut bytes = [0u8; 1802];
        for z in 0..30 {
            bytes[z * 30 + 15] = 4;
        }
        bytes[10 * 30 + 15] = 1;
        let track = Track::parse(&bytes).unwrap();
        let scene = Scene::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos"),
            &track,
        )
        .unwrap();
        let mut world = World::new(&car, &track).unwrap();
        world.place_on_scene(&scene);
        let start = world.position;
        for _ in 0..120 {
            world.tick_scene(&car, &track, &scene, 1).unwrap();
        }
        assert!(world.position[2] > start[2] + 60.0);
        assert_eq!(world.collisions, 0);
        assert_eq!(world.contacts, 4);
        assert!(world.state.0[grip::SURFACES..grip::SURFACES + 4]
            .iter()
            .all(|&s| s == 1));
        bytes[10 * 30 + 15] = 0xb4;
        let track = Track::parse(&bytes).unwrap();
        let mut world = World::new(&car, &track).unwrap();
        let heading = world.heading;
        world.heading += 1.0;
        world.reset(&car).unwrap();
        assert_eq!(world.heading, heading);
        assert_ne!(heading, 0.0);
    }
    #[test]
    fn driving_settles_and_boundary_collision_stops_the_car() {
        let car = Car::parse(include_bytes!("../../stunts_dos/CARPMIN.RES")).unwrap();
        let bytes = [0u8; 1802];
        let track = Track::parse(&bytes).unwrap();
        let mut world = World::new(&car, &track).unwrap();
        let start = world.position;
        for _ in 0..400 {
            world.tick(&car, &track, 1).unwrap();
        }
        assert!(world.position[2] < start[2]);
        assert!(world.position.iter().all(|n| n.is_finite()));
        assert!((0.25..0.9).contains(&world.position[1]));
        world.position[2] = 1.5;
        world.state.set_word(drivetrain::SPEED2, 10000);
        world.state.set_word(drivetrain::SPEED, 10000);
        world.tick(&car, &track, 1).unwrap();
        assert!(world.collisions > 0);
        assert_eq!(world.state.word(drivetrain::SPEED2), 0);
        world.reset(&car).unwrap();
        assert_eq!(world.position, start);
    }
}
