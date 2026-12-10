//! Synthesized driving audio. Independent of the original DOS sound routines.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use stunts_rs::{drivetrain, grip, prototype::World};
const RATE: u32 = 44100;
#[derive(Clone, Copy, Default)]
struct Controls {
    active: bool,
    rpm: f32,
    speed: f32,
    throttle: f32,
    skid: f32,
    deceleration: f32,
    rough: f32,
    horn: bool,
    volume: f32,
    impact: f32,
    shift: f32,
    landing: f32,
}
pub struct Audio {
    shared: Arc<Mutex<Controls>>,
    running: Arc<AtomicBool>,
    status: Arc<Mutex<String>>,
    worker: Option<std::thread::JoinHandle<()>>,
    previous: Option<(u32, u8, usize, f32)>,
    pub volume: f32,
    pub muted: bool,
}
impl Audio {
    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new(Controls::default()));
        let running = Arc::new(AtomicBool::new(true));
        let status = Arc::new(Mutex::new("starting".into()));
        let worker = {
            let shared = shared.clone();
            let running = running.clone();
            let status = status.clone();
            Some(std::thread::spawn(move || {
                if let Err(e) = output::run(shared, running, status.clone()) {
                    *status.lock().unwrap() = e;
                }
            }))
        };
        Self {
            shared,
            running,
            status,
            worker,
            previous: None,
            volume: 0.6,
            muted: false,
        }
    }
    pub fn status(&self) -> String {
        self.status.lock().unwrap().clone()
    }
    pub fn reset(&mut self) {
        self.previous = None;
        let mut c = self.shared.lock().unwrap();
        *c = Controls::default();
    }
    pub fn observe(&mut self, world: &World) {
        let speed = world.state.word(drivetrain::SPEED2) as f32 / 256.0 * 0.44704;
        let gear = world.state.0[drivetrain::GEAR];
        if let Some((collisions, old_gear, contacts, old_speed)) = self.previous {
            let mut c = self.shared.lock().unwrap();
            c.deceleration = if world.collisions == collisions && contacts > 0 && world.contacts > 0
            {
                ((old_speed - speed) / stunts_rs::prototype::STEP).max(0.0)
            } else {
                0.0
            };
            if world.collisions != collisions && old_speed > 0.8 {
                c.impact = c.impact.max((old_speed / 35.0).clamp(0.2, 1.0));
            }
            if gear != old_gear {
                c.shift = 1.0;
            }
            if contacts == 0 && world.contacts > 0 {
                c.landing = 0.5;
            }
        }
        self.previous = Some((world.collisions, gear, world.contacts, speed));
    }
    pub fn update(&self, world: Option<&World>, input: u8, active: bool, horn: bool) {
        let mut c = self.shared.lock().unwrap();
        c.active = active && world.is_some();
        c.horn = horn;
        c.volume = if self.muted { 0.0 } else { self.volume };
        if let Some(w) = world {
            c.rpm = w.state.word(drivetrain::RPM) as f32;
            c.speed = w.state.word(drivetrain::SPEED2) as f32 / 256.0 * 0.44704;
            c.throttle = if input & 1 != 0 { 1.0 } else { 0.0 };
            let grounded = w.contacts > 0;
            // Match the path's actual lateral load. Unclamped wheel angle used
            // to report a full skid during small, otherwise stable corrections.
            let corner = ((w.cornering_load() - 0.85) / 0.15).clamp(0.0, 1.0) * 0.45;
            let braking = if input & 2 != 0 {
                ((c.deceleration - 7.0) / 5.0).clamp(0.0, 1.0) * 0.6
            } else {
                0.0
            };
            c.skid = if grounded && c.speed > 3.0 {
                corner.max(braking).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let offroad = w.state.0[grip::SURFACES..grip::SURFACES + 4]
                .iter()
                .filter(|&&s| s == 0 || s == 2 || s == 4)
                .count() as f32
                / 4.0;
            c.rough = if grounded { offroad } else { 0.0 };
        }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
#[derive(Default)]
struct Synth {
    engine: f32,
    squeal: f32,
    horn: f32,
    rpm: f32,
    gain: f32,
    load: f32,
    skid: f32,
    road: f32,
    wind: f32,
    horn_gain: f32,
    impact: f32,
    shift: f32,
    landing: f32,
    noise: u32,
    low: f32,
}
impl Synth {
    fn render(&mut self, c: Controls, output: &mut [i16]) {
        self.impact = self.impact.max(c.impact);
        self.shift = self.shift.max(c.shift);
        self.landing = self.landing.max(c.landing);
        if !c.active {
            self.impact = 0.0;
            self.shift = 0.0;
            self.landing = 0.0;
        }
        let tau = std::f32::consts::TAU;
        for sample in output {
            self.rpm += (c.rpm.clamp(600.0, 18000.0) - self.rpm) * 0.0008;
            self.load += (c.throttle - self.load) * 0.001;
            self.gain += ((if c.active {
                c.volume.clamp(0.0, 1.0)
            } else {
                0.0
            }) - self.gain)
                * 0.003;
            self.skid += (c.skid - self.skid) * 0.001;
            self.road += (c.rough - self.road) * 0.001;
            self.horn_gain += ((if c.horn { 1.0 } else { 0.0 }) - self.horn_gain) * 0.002;
            self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (self.noise >> 8) as f32 / 8388608.0 - 1.0;
            self.low += (noise - self.low) * 0.05;
            self.wind += (noise - self.wind) * 0.012;
            self.engine = (self.engine + self.rpm / 60.0 * 2.0 / RATE as f32).fract();
            self.squeal = (self.squeal + (1150.0 + self.low * 160.0) / RATE as f32).fract();
            self.horn = (self.horn + 370.0 / RATE as f32).fract();
            let phase = self.engine * tau;
            let engine = (phase.sin() * 0.58
                + (phase * 2.0).sin() * 0.23
                + (phase * 3.0).sin() * 0.11
                + noise * 0.055 * (0.5 + 0.5 * phase.sin()))
                * (0.15 + self.load * 0.14)
                * (1.0 - self.shift * 0.45);
            let skid =
                ((self.squeal * tau).sin() * 0.55 + (noise - self.low) * 0.22) * self.skid * 0.19;
            let rolling = (self.low * (0.018 + self.road * 0.11) + self.wind * 0.16)
                * (c.speed / 45.0).clamp(0.0, 1.3);
            let horn = ((self.horn * tau).sin() + (self.horn * tau * 1.25).sin() * 0.45)
                * self.horn_gain
                * 0.15;
            let impact = (self.low * 1.7 + noise * 0.3) * self.impact * 0.48;
            let shift = noise * self.shift * 0.045;
            let landing = self.low * self.landing * 0.4;
            self.impact *= 0.99965;
            self.shift *= 0.9988;
            self.landing *= 0.9996;
            let mixed = (engine + skid + rolling + horn + impact + shift + landing) * self.gain;
            *sample = (mixed.clamp(-0.95, 0.95) * i16::MAX as f32) as i16;
        }
    }
}
#[cfg(windows)]
mod output {
    use super::*;
    use std::{ffi::c_void, ptr, time::Duration};
    #[repr(C, packed(2))]
    struct Format {
        tag: u16,
        channels: u16,
        rate: u32,
        bytes: u32,
        align: u16,
        bits: u16,
        extra: u16,
    }
    #[repr(C)]
    struct Header {
        data: *mut i16,
        length: u32,
        recorded: u32,
        user: usize,
        flags: u32,
        loops: u32,
        next: *mut Header,
        reserved: usize,
    }
    #[link(name = "winmm")]
    extern "system" {
        fn waveOutOpen(
            handle: *mut *mut c_void,
            device: u32,
            format: *const Format,
            callback: usize,
            instance: usize,
            flags: u32,
        ) -> u32;
        fn waveOutPrepareHeader(handle: *mut c_void, header: *mut Header, size: u32) -> u32;
        fn waveOutWrite(handle: *mut c_void, header: *mut Header, size: u32) -> u32;
        fn waveOutReset(handle: *mut c_void) -> u32;
        fn waveOutUnprepareHeader(handle: *mut c_void, header: *mut Header, size: u32) -> u32;
        fn waveOutClose(handle: *mut c_void) -> u32;
    }
    pub(super) fn run(
        shared: Arc<Mutex<Controls>>,
        running: Arc<AtomicBool>,
        status: Arc<Mutex<String>>,
    ) -> Result<(), String> {
        let format = Format {
            tag: 1,
            channels: 1,
            rate: RATE,
            bytes: RATE * 2,
            align: 2,
            bits: 16,
            extra: 0,
        };
        let mut handle = ptr::null_mut();
        // Stable boxed headers and sample blocks remain alive until reset/unprepare/close.
        unsafe {
            let result = waveOutOpen(&mut handle, u32::MAX, &format, 0, 0, 0);
            if result != 0 {
                return Err(format!("Audio unavailable (Windows {result})"));
            }
            let mut samples: Vec<Box<[i16; 512]>> = (0..3).map(|_| Box::new([0; 512])).collect();
            let mut headers: Vec<Box<Header>> = samples
                .iter_mut()
                .map(|b| {
                    Box::new(Header {
                        data: b.as_mut_ptr(),
                        length: 1024,
                        recorded: 0,
                        user: 0,
                        flags: 0,
                        loops: 0,
                        next: ptr::null_mut(),
                        reserved: 0,
                    })
                })
                .collect();
            let size = std::mem::size_of::<Header>() as u32;
            let mut prepared = 0;
            let mut error = None;
            for h in &mut headers {
                let result = waveOutPrepareHeader(handle, &mut **h, size);
                if result != 0 {
                    error = Some(format!("Audio preparation failed ({result})"));
                    break;
                }
                prepared += 1;
            }
            let mut first = [true; 3];
            let mut synth = Synth::default();
            if error.is_none() {
                *status.lock().unwrap() = "Windows PCM 44100 Hz".into();
            }
            while error.is_none() && running.load(Ordering::Relaxed) {
                for i in 0..3 {
                    // Driver changes flags asynchronously; volatile reads observe buffer completion.
                    if first[i] || ptr::read_volatile(ptr::addr_of!(headers[i].flags)) & 1 != 0 {
                        first[i] = false;
                        let controls = {
                            let mut c = shared.lock().unwrap();
                            let snapshot = *c;
                            c.impact = 0.0;
                            c.shift = 0.0;
                            c.landing = 0.0;
                            snapshot
                        };
                        synth.render(controls, &mut *samples[i]);
                        let result = waveOutWrite(handle, &mut *headers[i], size);
                        if result != 0 {
                            error = Some(format!("Audio playback failed ({result})"));
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            waveOutReset(handle);
            for h in headers.iter_mut().take(prepared) {
                waveOutUnprepareHeader(handle, &mut **h, size);
            }
            waveOutClose(handle);
            if let Some(e) = error {
                return Err(e);
            }
        }
        Ok(())
    }
}
#[cfg(not(windows))]
mod output {
    use super::*;
    pub(super) fn run(
        _: Arc<Mutex<Controls>>,
        _: Arc<AtomicBool>,
        _: Arc<Mutex<String>>,
    ) -> Result<(), String> {
        Err("Audio output currently requires Windows".into())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn energy(samples: &[i16]) -> f32 {
        samples.iter().map(|&s| (s as f32).powi(2)).sum::<f32>() / samples.len() as f32
    }
    #[test]
    fn driving_events_ground_contact_mute_and_reset_control_audio() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        let catalog = stunts_rs::frontend::Catalog::load(&root).unwrap();
        let mut race = stunts_rs::session::Session::load(&root, &catalog, 0, 0).unwrap();
        let mut audio = Audio {
            shared: Arc::new(Mutex::new(Controls::default())),
            running: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new("test".into())),
            worker: None,
            previous: None,
            volume: 0.6,
            muted: false,
        };
        race.world.state.set_word(drivetrain::SPEED2, 100 * 256);
        audio.observe(&race.world);
        race.world.collisions += 1;
        race.world.state.0[drivetrain::GEAR] += 1;
        audio.observe(&race.world);
        assert!(audio.shared.lock().unwrap().impact > 0.0);
        assert_eq!(audio.shared.lock().unwrap().shift, 1.0);
        race.world.contacts = 0;
        audio.observe(&race.world);
        audio.update(Some(&race.world), 2, true, false);
        assert_eq!(audio.shared.lock().unwrap().skid, 0.0);
        race.world.contacts = 4;
        audio.observe(&race.world);
        audio.update(Some(&race.world), 2, true, true);
        assert_eq!(audio.shared.lock().unwrap().skid, 0.0);
        assert!(audio.shared.lock().unwrap().landing > 0.0);
        audio.muted = true;
        audio.update(Some(&race.world), 0, true, false);
        assert_eq!(audio.shared.lock().unwrap().volume, 0.0);
        audio.reset();
        let controls = *audio.shared.lock().unwrap();
        assert_eq!(controls.impact + controls.shift + controls.landing, 0.0);
        assert!(audio.previous.is_none());
    }
    #[test]
    fn stable_corrections_and_normal_braking_do_not_sound_like_a_skid() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../stunts_dos");
        let catalog = stunts_rs::frontend::Catalog::load(&root).unwrap();
        let mut race = stunts_rs::session::Session::load(&root, &catalog, 0, 0).unwrap();
        let mut audio = Audio {
            shared: Arc::new(Mutex::new(Controls::default())),
            running: Arc::new(AtomicBool::new(false)),
            status: Arc::new(Mutex::new("test".into())),
            worker: None,
            previous: None,
            volume: 0.6,
            muted: false,
        };
        race.world.state.set_word(drivetrain::SPEED2, 100 * 256);
        race.world.state.set_word(grip::STEERING, 4);
        race.world.state.0[grip::SLIDING] = 1;
        audio.observe(&race.world);
        audio.update(Some(&race.world), 0, true, false);
        assert_eq!(audio.shared.lock().unwrap().skid, 0.0);
        race.world.state.set_word(grip::STEERING, 0);
        race.world
            .state
            .set_word(drivetrain::SPEED2, 100 * 256 - 100);
        audio.observe(&race.world);
        audio.update(Some(&race.world), 2, true, false);
        assert_eq!(audio.shared.lock().unwrap().skid, 0.0);
        race.world.state.set_word(grip::STEERING, 240);
        audio.update(Some(&race.world), 0, true, false);
        let corner = audio.shared.lock().unwrap().skid;
        assert!(corner > 0.0 && corner <= 0.45);
        race.world.state.set_word(grip::STEERING, 0);
        race.world
            .state
            .set_word(drivetrain::SPEED2, 100 * 256 - 500);
        audio.observe(&race.world);
        audio.update(Some(&race.world), 2, true, false);
        assert!(audio.shared.lock().unwrap().skid > 0.0);
        race.world.contacts = 0;
        audio.update(Some(&race.world), 2, true, false);
        assert_eq!(audio.shared.lock().unwrap().skid, 0.0);
    }

    #[test]
    fn synthesis_is_bounded_varies_with_rpm_and_fades_to_silence() {
        let mut a = Synth::default();
        let mut low = vec![0; 44100];
        let mut high = vec![0; 44100];
        let mut c = Controls {
            active: true,
            rpm: 2000.0,
            volume: 0.6,
            ..Default::default()
        };
        a.render(c, &mut low);
        c.rpm = 8000.0;
        a.render(c, &mut high);
        let power = |samples: &[i16], frequency: f32| {
            let mut real = 0.0_f64;
            let mut imaginary = 0.0_f64;
            for (i, &sample) in samples.iter().enumerate().skip(22050) {
                let angle = i as f64 * std::f64::consts::TAU * frequency as f64 / RATE as f64;
                real += sample as f64 * angle.cos();
                imaginary += sample as f64 * angle.sin();
            }
            real * real + imaginary * imaginary
        };
        assert!(energy(&low) > 1000.0);
        assert!(power(&low, 2000.0 / 30.0) > power(&low, 8000.0 / 30.0) * 4.0);
        assert!(power(&high, 8000.0 / 30.0) > power(&high, 2000.0 / 30.0) * 4.0);
        c.active = false;
        a.render(c, &mut low);
        assert!(low[40000..].iter().all(|&s| s == 0));
        c.active = true;
        c.volume = 1.0;
        c.skid = 1.0;
        c.horn = true;
        c.impact = 1.0;
        c.landing = 1.0;
        a.render(c, &mut high);
        assert!(high.iter().all(|&s| s.abs() < i16::MAX));
        c.volume = 0.0;
        a.render(c, &mut low);
        assert!(low[40000..].iter().all(|&s| s == 0));
    }
    #[test]
    fn effects_add_distinct_signals() {
        let base = Controls {
            active: true,
            rpm: 3000.0,
            volume: 0.6,
            ..Default::default()
        };
        let mut quiet = vec![0; 8192];
        Synth::default().render(base, &mut quiet);
        for c in [
            Controls { skid: 1.0, ..base },
            Controls { horn: true, ..base },
            Controls {
                impact: 1.0,
                ..base
            },
            Controls { shift: 1.0, ..base },
            Controls {
                landing: 1.0,
                ..base
            },
            Controls {
                speed: 40.0,
                rough: 1.0,
                ..base
            },
        ] {
            let mut samples = vec![0; 8192];
            Synth::default().render(c, &mut samples);
            assert_ne!(samples, quiet);
            assert!(energy(&samples) > 0.0);
        }
    }
}
