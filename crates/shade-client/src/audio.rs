//! The room's sounds through game-audio's director: kira natively, Web Audio in the browser. The
//! clips are generated tones and noise.

use game_audio::{AudioSettings, CueEvent, Director, DirectorConfig, SoundManifest};
use render_engine::glam::Vec3;
use shade_sim::Event;

const MANIFEST: &str = r#"{
  "attenuation": { "min_distance": 12, "max_distance": 60 },
  "clips": [
    { "id": "in", "source": { "tone": { "frequency_hz": 196, "duration_ms": 620, "waveform": "sine", "amplitude": 0.5 } } },
    { "id": "in_low", "source": { "tone": { "frequency_hz": 98, "duration_ms": 780, "waveform": "sine", "amplitude": 0.5 } } },
    { "id": "out", "source": { "tone": { "frequency_hz": 294, "duration_ms": 520, "waveform": "sine", "amplitude": 0.45 } } },
    { "id": "wood", "source": { "tone": { "frequency_hz": 170, "duration_ms": 42, "waveform": "noise", "amplitude": 0.5 } } },
    { "id": "plaster", "source": { "tone": { "frequency_hz": 520, "duration_ms": 30, "waveform": "noise", "amplitude": 0.3 } } },
    { "id": "thud", "source": { "tone": { "frequency_hz": 82, "duration_ms": 130, "waveform": "noise", "amplitude": 0.7 } } },
    { "id": "grip", "source": { "tone": { "frequency_hz": 330, "duration_ms": 45, "waveform": "square", "amplitude": 0.14 } } },
    { "id": "scrape", "source": { "tone": { "frequency_hz": 120, "duration_ms": 150, "waveform": "noise", "amplitude": 0.3 } } },
    { "id": "ratchet", "source": { "tone": { "frequency_hz": 880, "duration_ms": 18, "waveform": "square", "amplitude": 0.14 } } },
    { "id": "shutter", "source": { "tone": { "frequency_hz": 140, "duration_ms": 210, "waveform": "noise", "amplitude": 0.6 } } },
    { "id": "tick", "source": { "tone": { "frequency_hz": 1250, "duration_ms": 14, "waveform": "square", "amplitude": 0.12 } } },
    { "id": "roll", "source": { "tone": { "frequency_hz": 96, "duration_ms": 160, "waveform": "noise", "amplitude": 0.22 } } },
    { "id": "swing", "source": { "tone": { "frequency_hz": 68, "duration_ms": 420, "waveform": "sine", "amplitude": 0.4 } } },
    { "id": "cart", "source": { "tone": { "frequency_hz": 74, "duration_ms": 210, "waveform": "noise", "amplitude": 0.32 } } },
    { "id": "wheel", "source": { "tone": { "frequency_hz": 640, "duration_ms": 22, "waveform": "square", "amplitude": 0.12 } } },
    { "id": "pulley", "source": { "tone": { "frequency_hz": 410, "duration_ms": 34, "waveform": "saw", "amplitude": 0.12 } } },
    { "id": "no", "source": { "tone": { "frequency_hz": 104, "duration_ms": 160, "waveform": "saw", "amplitude": 0.22 } } },
    { "id": "back", "source": { "tone": { "frequency_hz": 247, "duration_ms": 190, "waveform": "sine", "amplitude": 0.35 } } },
    { "id": "won", "source": { "tone": { "frequency_hz": 392, "duration_ms": 900, "waveform": "sine", "amplitude": 0.4 } } },
    { "id": "won_high", "source": { "tone": { "frequency_hz": 587, "duration_ms": 1100, "waveform": "sine", "amplitude": 0.3 } } }
  ],
  "cues": [
    { "kind": "wall.in", "clips": ["in"], "priority": 80, "max_voices": 1, "gain_db": -5 },
    { "kind": "wall.in.low", "clips": ["in_low"], "priority": 80, "max_voices": 1, "gain_db": -5 },
    { "kind": "wall.out", "clips": ["out"], "priority": 80, "max_voices": 1, "gain_db": -5 },
    { "kind": "step.room", "clips": ["wood"], "max_voices": 2, "gain_db": -13, "pitch_jitter": 0.16, "spatial": true },
    { "kind": "step.wall", "clips": ["plaster"], "max_voices": 2, "gain_db": -15, "pitch_jitter": 0.16 },
    { "kind": "land", "clips": ["thud"], "max_voices": 1, "gain_db": -9, "pitch_jitter": 0.1 },
    { "kind": "hold", "clips": ["grip"], "max_voices": 1, "gain_db": -9, "pitch_jitter": 0.05 },
    { "kind": "push", "clips": ["scrape"], "max_voices": 1, "gain_db": -14, "cooldown_ms": 130, "pitch_jitter": 0.12, "spatial": true },
    { "kind": "crank", "clips": ["ratchet"], "max_voices": 1, "gain_db": -11, "cooldown_ms": 70, "pitch_jitter": 0.04, "spatial": true },
    { "kind": "shutter", "clips": ["shutter"], "max_voices": 1, "gain_db": -6 },
    { "kind": "clock.tick", "clips": ["tick"], "max_voices": 2, "gain_db": -14, "pitch_jitter": 0.02, "spatial": true },
    { "kind": "roll", "clips": ["roll"], "max_voices": 2, "gain_db": -18, "pitch_jitter": 0.06, "spatial": true },
    { "kind": "swing", "clips": ["swing"], "max_voices": 1, "gain_db": -13, "spatial": true },
    { "kind": "cart", "clips": ["cart"], "max_voices": 2, "gain_db": -16, "pitch_jitter": 0.06, "spatial": true },
    { "kind": "wheel", "clips": ["wheel"], "max_voices": 2, "gain_db": -13, "pitch_jitter": 0.03, "spatial": true },
    { "kind": "pulley", "clips": ["pulley"], "max_voices": 2, "gain_db": -14, "pitch_jitter": 0.03, "spatial": true },
    { "kind": "refused", "clips": ["no"], "max_voices": 1, "gain_db": -10, "cooldown_ms": 200 },
    { "kind": "back", "clips": ["back"], "max_voices": 1, "gain_db": -9 },
    { "kind": "solved", "clips": ["won"], "priority": 90, "max_voices": 1, "gain_db": -6 },
    { "kind": "solved.high", "clips": ["won_high"], "priority": 90, "max_voices": 1, "gain_db": -9 }
  ]
}"#;

#[cfg(not(target_arch = "wasm32"))]
type Output = Option<game_audio::KiraBackend>;
#[cfg(target_arch = "wasm32")]
type Output = game_audio::WebAudioBackend;

pub struct Sounds {
    director: Director,
    output: Output,
    volume: f32,
    cues: u64,
}

impl Sounds {
    pub fn new() -> Self {
        let manifest = SoundManifest::from_json(MANIFEST).expect("the sound manifest parses");
        #[cfg(not(target_arch = "wasm32"))]
        let output = game_audio::KiraBackend::new()
            .inspect_err(|error| eprintln!("audio unavailable: {error}"))
            .ok();
        #[cfg(target_arch = "wasm32")]
        let output = game_audio::WebAudioBackend::new("");
        Self {
            director: Director::new(manifest, DirectorConfig::default()),
            output,
            volume: 1.0,
            cues: 0,
        }
    }

    /// The whole sound's loudness, 0 to 1.
    pub fn set_volume(&mut self, volume: f32) {
        if (self.volume - volume).abs() > 1e-4 {
            self.volume = volume;
            self.director.apply_settings(AudioSettings {
                master: volume,
                ..AudioSettings::default()
            });
        }
    }

    /// Call from a user gesture: the browser starts audio only after one.
    pub fn unlock(&mut self) {
        #[cfg(target_arch = "wasm32")]
        self.output.unlock();
    }

    pub fn cue(&mut self, kind: &str, at: Option<Vec3>, now_ms: f64) {
        if self.volume <= 0.0 {
            return;
        }
        self.cues += 1;
        let mut event = CueEvent::new(format!("{kind}:{}", self.cues), kind);
        if let Some(at) = at {
            event = event.at(at.to_array());
        }
        self.director.trigger(&event, now_ms);
    }

    pub fn tick(&mut self, events: &[Event], now_ms: f64) {
        for event in events {
            let kinds: &[&str] = match event {
                Event::SteppedIn => &["wall.in", "wall.in.low"],
                Event::SteppedOut => &["wall.out"],
                Event::Landed => &["land"],
                Event::TookHold(_) | Event::LetGo(_) | Event::Turned(_) => &["hold"],
                Event::Shutter(_) | Event::Arrived(_) | Event::Blocked(_) => &["shutter"],
                Event::Shifted(_) => &["push", "hold"],
                Event::Started(_) => &["hold", "crank"],
                Event::Refused(_) => &["refused"],
                Event::Fell | Event::Squeezed => &["back"],
                Event::Solved => &["solved", "solved.high"],
                Event::Jumped => &[],
            };
            for kind in kinds {
                self.cue(kind, None, now_ms);
            }
        }
    }

    /// Plays what is due, heard from the camera.
    pub fn pump(&mut self, eye: Vec3, right: Vec3) {
        self.director.set_listener(eye.to_array(), right.to_array());
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(output) = &mut self.output {
            self.director.pump(output);
        } else {
            self.director.drain();
        }
        #[cfg(target_arch = "wasm32")]
        self.director.pump(&mut self.output);
    }
}
