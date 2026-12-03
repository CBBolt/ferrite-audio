use serde::{Deserialize, Serialize};
use std::any::Any;
use std::f32::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectTypeSelection {
    Gain,
    Limiter,
    NoiseGate,
    LowPass,
    HighPass,
    Delay,
    Chorus,
    Varispeed,
    RingMod,
    Bitcrusher,
    Tremolo,
    Distortion,
}

impl EffectTypeSelection {
    pub const ALL: [Self; 12] = [
        Self::Gain,
        Self::Limiter,
        Self::NoiseGate,
        Self::LowPass,
        Self::HighPass,
        Self::Delay,
        Self::Chorus,
        Self::Varispeed,
        Self::RingMod,
        Self::Bitcrusher,
        Self::Tremolo,
        Self::Distortion,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Self::Gain => "Gain",
            Self::Limiter => "Limiter",
            Self::NoiseGate => "Noise Gate",
            Self::LowPass => "Low-Pass Filter",
            Self::HighPass => "High-Pass Filter",
            Self::Delay => "Delay",
            Self::Chorus => "Chorus",
            Self::Varispeed => "Varispeed",
            Self::RingMod => "Ring Modulator",
            Self::Bitcrusher => "Bitcrusher",
            Self::Tremolo => "Tremolo",
            Self::Distortion => "Distortion / Overdrive",
        }
    }

    pub fn summary(&self) -> &'static str {
        match self {
            Self::Gain => "Adjusts overall signal level (1.0 = unchanged, >1.0 = boost).",
            Self::Limiter => "Caps peaks at the threshold so loud signals do not clip past it.",
            Self::NoiseGate => "Silences quiet background noise below the threshold after release_ms.",
            Self::LowPass => "Softens highs using a normalized cutoff factor (lower = darker, 1.0 = full).",
            Self::HighPass => "Trims low-end rumble using a normalized cutoff factor (higher = more cut).",
            Self::Delay => "Creates echoes using delay time, feedback repeats, and wet/dry mix.",
            Self::Chorus => "Thickens audio with a modulated short delay and LFO rate/depth.",
            Self::Varispeed => "Changes playback speed (1.0 = normal), affecting both pitch and timing.",
            Self::RingMod => "Multiplies audio by a sine wave for metallic or robotic tones.",
            Self::Bitcrusher => "Lowers bit depth and downsamples for retro lo-fi texture.",
            Self::Tremolo => "Pulses volume up and down at a set rate and depth.",
            Self::Distortion => "Adds soft/hard tanh saturation as drive increases.",
        }
    }

    pub fn best_values(&self) -> &'static str {
        match self {
            Self::Gain => "Gain: 1.0 (or 1.1–1.5 for quiet sources)",
            Self::Limiter => "Threshold: 0.90–0.95",
            Self::NoiseGate => "Threshold: 0.015–0.03, Release: 80–150 ms",
            Self::LowPass => "Cutoff: 0.35–0.65 (subtle) / 0.15–0.25 (muffled)",
            Self::HighPass => "Cutoff: 0.70–0.90",
            Self::Delay => "Delay: 200–350 ms, Feedback: 0.30–0.45, Mix: 0.20–0.35",
            Self::Chorus => "Rate: 0.8–1.8 Hz, Depth: 3–6 ms, Mix: 0.25–0.40",
            Self::Varispeed => "Speed: 0.85–1.15 (subtle) / 0.75 or 1.3 (stylized)",
            Self::RingMod => "Frequency: 30–120 Hz (gritty) / 200–600 Hz (metallic)",
            Self::Bitcrusher => "Bits: 6–10, Downsample: 2–6",
            Self::Tremolo => "Rate: 3–6 Hz, Depth: 0.40–0.70",
            Self::Distortion => "Drive: 3–8 (warm) / 15–30 (heavy)",
        }
    }
}

/// Serializable effect configuration for JSON config files and presets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "params")]
pub enum EffectConfig {
    Gain { gain: f32 },
    Limiter { threshold: f32 },
    NoiseGate { threshold: f32, release_ms: f32 },
    LowPass { cutoff: f32 },
    HighPass { cutoff: f32 },
    Delay { delay_ms: f32, feedback: f32, mix: f32 },
    Chorus { rate: f32, depth_ms: f32, mix: f32 },
    Varispeed { speed: f32 },
    RingMod { frequency: f32 },
    Bitcrusher { bit_depth: u32, downsample_factor: usize },
    Tremolo { rate: f32, depth: f32 },
    Distortion { drive: f32 },
}

impl EffectConfig {
    pub fn into_effect(&self) -> Box<dyn AudioEffect> {
        match *self {
            Self::Gain { gain } => Box::new(GainEffect::new(gain)),
            Self::Limiter { threshold } => Box::new(LimiterEffect::new(threshold)),
            Self::NoiseGate { threshold, release_ms } => {
                Box::new(NoiseGateEffect::new(threshold, release_ms))
            }
            Self::LowPass { cutoff } => Box::new(LowPassFilter::new(cutoff)),
            Self::HighPass { cutoff } => Box::new(HighPassFilter::new(cutoff)),
            Self::Delay { delay_ms, feedback, mix } => {
                Box::new(DelayEffect::new(delay_ms, feedback, mix))
            }
            Self::Chorus { rate, depth_ms, mix } => {
                Box::new(ChorusEffect::new(rate, depth_ms, mix))
            }
            Self::Varispeed { speed } => Box::new(VarispeedEffect::new(speed)),
            Self::RingMod { frequency } => Box::new(RingModulator::new(frequency)),
            Self::Bitcrusher { bit_depth, downsample_factor } => {
                Box::new(BitcrusherEffect::new(bit_depth, downsample_factor))
            }
            Self::Tremolo { rate, depth } => Box::new(TremoloEffect::new(rate, depth)),
            Self::Distortion { drive } => Box::new(DistortionEffect::new(drive)),
        }
    }

    pub fn into_effect_with_sample_rate(&self, _sample_rate: f32) -> Box<dyn AudioEffect> {
        match *self {
            Self::NoiseGate { threshold, release_ms } => {
                Box::new(NoiseGateEffect::with_sample_rate(threshold, release_ms, _sample_rate))
            }
            Self::Delay { delay_ms, feedback, mix } => {
                Box::new(DelayEffect::with_sample_rate(delay_ms, feedback, mix, _sample_rate))
            }
            Self::Chorus { rate, depth_ms, mix } => {
                Box::new(ChorusEffect::with_sample_rate(rate, depth_ms, mix, _sample_rate))
            }
            Self::RingMod { frequency } => {
                Box::new(RingModulator::with_sample_rate(frequency, _sample_rate))
            }
            Self::Tremolo { rate, depth } => {
                Box::new(TremoloEffect::with_sample_rate(rate, depth, _sample_rate))
            }
            _ => self.into_effect(),
        }
    }
}

/// UI configuration state holding slider values in the frontend.
#[derive(Debug, Clone, Copy)]
pub struct EffectConfigState {
    pub selected_type: EffectTypeSelection,
    pub gain_val: f32,
    pub limiter_val: f32,
    pub gate_threshold: f32,
    pub gate_release_ms: f32,
    pub cutoff_val: f32,
    pub delay_ms: f32,
    pub delay_fb: f32,
    pub delay_mix: f32,
    pub chorus_rate: f32,
    pub chorus_depth_ms: f32,
    pub chorus_mix: f32,
    pub speed_val: f32,
    pub freq_val: f32,
    pub bits_val: u32,
    pub downsample_val: usize,
    pub tremolo_rate: f32,
    pub tremolo_depth: f32,
    pub distortion_drive: f32,
}

impl Default for EffectConfigState {
    fn default() -> Self {
        Self {
            selected_type: EffectTypeSelection::Bitcrusher,
            gain_val: 1.0,
            limiter_val: 0.95,
            gate_threshold: 0.02,
            gate_release_ms: 80.0,
            cutoff_val: 0.5,
            delay_ms: 250.0,
            delay_fb: 0.4,
            delay_mix: 0.3,
            chorus_rate: 1.2,
            chorus_depth_ms: 4.0,
            chorus_mix: 0.35,
            speed_val: 1.0,
            freq_val: 40.0,
            bits_val: 8,
            downsample_val: 2,
            tremolo_rate: 4.0,
            tremolo_depth: 0.7,
            distortion_drive: 5.0,
        }
    }
}

impl EffectConfigState {
    /// Converts the currently selected UI sliders into a serializable `EffectConfig`.
    pub fn to_effect_config(&self) -> EffectConfig {
        match self.selected_type {
            EffectTypeSelection::Gain => EffectConfig::Gain { gain: self.gain_val },
            EffectTypeSelection::Limiter => EffectConfig::Limiter {
                threshold: self.limiter_val,
            },
            EffectTypeSelection::NoiseGate => EffectConfig::NoiseGate {
                threshold: self.gate_threshold,
                release_ms: self.gate_release_ms,
            },
            EffectTypeSelection::LowPass => EffectConfig::LowPass {
                cutoff: self.cutoff_val,
            },
            EffectTypeSelection::HighPass => EffectConfig::HighPass {
                cutoff: self.cutoff_val,
            },
            EffectTypeSelection::Delay => EffectConfig::Delay {
                delay_ms: self.delay_ms,
                feedback: self.delay_fb,
                mix: self.delay_mix,
            },
            EffectTypeSelection::Chorus => EffectConfig::Chorus {
                rate: self.chorus_rate,
                depth_ms: self.chorus_depth_ms,
                mix: self.chorus_mix,
            },
            EffectTypeSelection::Varispeed => EffectConfig::Varispeed {
                speed: self.speed_val,
            },
            EffectTypeSelection::RingMod => EffectConfig::RingMod {
                frequency: self.freq_val,
            },
            EffectTypeSelection::Bitcrusher => EffectConfig::Bitcrusher {
                bit_depth: self.bits_val,
                downsample_factor: self.downsample_val,
            },
            EffectTypeSelection::Tremolo => EffectConfig::Tremolo {
                rate: self.tremolo_rate,
                depth: self.tremolo_depth,
            },
            EffectTypeSelection::Distortion => EffectConfig::Distortion {
                drive: self.distortion_drive,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct StereoPair<T> {
    l: T,
    r: T,
}

impl<T: Clone> StereoPair<T> {
    fn splat(val: T) -> Self {
        Self {
            l: val.clone(),
            r: val,
        }
    }
}

impl<T> StereoPair<T> {
    fn for_each_mut(&mut self, mut f: impl FnMut(&mut T)) {
        f(&mut self.l);
        f(&mut self.r);
    }
}

pub trait AudioEffect: Send + Sync {
    fn process_stereo(&mut self, stereo: (f32, f32)) -> (f32, f32);
    fn reset(&mut self);
    fn name(&self) -> &'static str;
    fn to_config(&self) -> Option<EffectConfig> {
        None
    }
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

fn sanitize_sample(sample: f32) -> f32 {
    if sample.is_finite() { sample } else { 0.0 }
}

// // --- 1. Gain ---

// pub struct GainEffect {
//     pub gain: f32,
// }

// impl GainEffect {
//     pub fn new(gain: f32) -> Self {
//         Self {
//             gain: gain.clamp(0.0, 4.0),
//         }
//     }
// }

// impl AudioEffect for GainEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         sample * self.gain.clamp(0.0, 4.0)
//     }

//     fn reset(&mut self) {}
//     fn name(&self) -> &'static str { "Gain" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Gain { gain: self.gain })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 2. Limiter ---

// pub struct LimiterEffect {
//     pub threshold: f32,
// }

// impl LimiterEffect {
//     pub fn new(threshold: f32) -> Self {
//         Self {
//             threshold: threshold.clamp(0.05, 1.0),
//         }
//     }
// }

// impl AudioEffect for LimiterEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         let t = self.threshold.clamp(0.05, 1.0);
//         sample.clamp(-t, t)
//     }

//     fn reset(&mut self) {}
//     fn name(&self) -> &'static str { "Limiter" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Limiter {
//             threshold: self.threshold,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 3. Noise Gate ---

// pub struct NoiseGateEffect {
//     pub threshold: f32,
//     pub release_ms: f32,
//     envelope: f32,
//     sample_rate: f32,
//     cached_release_ms: f32,
//     cached_sample_rate: f32,
//     coeff: f32,
// }

// impl NoiseGateEffect {
//     pub fn new(threshold: f32, release_ms: f32) -> Self {
//         Self::with_sample_rate(threshold, release_ms, 44100.0)
//     }

//     fn sanitize_release_ms(ms: f32) -> f32 {
//         if ms.is_finite() { ms.clamp(5.0, 2000.0) } else { 80.0 }
//     }

//     fn sanitize_threshold(th: f32) -> f32 {
//         if th.is_finite() { th.clamp(0.0, 0.5) } else { 0.02 }
//     }

//     fn sanitize_sample_rate(sr: f32) -> f32 {
//         if sr.is_finite() && sr >= 8000.0 { sr.min(192000.0) } else { 44100.0 }
//     }

//     fn compute_coeff(release_ms: f32, sample_rate: f32) -> f32 {
//         let release_samples = ((release_ms / 1000.0) * sample_rate).max(1.0);
//         (1.0 - (-1.0 / release_samples).exp()).clamp(0.0, 1.0)
//     }

//     pub fn with_sample_rate(threshold: f32, release_ms: f32, sample_rate: f32) -> Self {
//         let threshold = Self::sanitize_threshold(threshold);
//         let release_ms = Self::sanitize_release_ms(release_ms);
//         let sample_rate = Self::sanitize_sample_rate(sample_rate);
//         let coeff = Self::compute_coeff(release_ms, sample_rate);

//         Self {
//             threshold,
//             release_ms,
//             envelope: 0.0,
//             sample_rate,
//             cached_release_ms: release_ms,
//             cached_sample_rate: sample_rate,
//             coeff,
//         }
//     }
// }

// impl AudioEffect for NoiseGateEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         if !sample.is_finite() {
//             self.envelope = 0.0;
//             return 0.0;
//         }

//         let threshold = Self::sanitize_threshold(self.threshold);
//         let release_ms = Self::sanitize_release_ms(self.release_ms);
//         let sample_rate = Self::sanitize_sample_rate(self.sample_rate);

//         if (release_ms - self.cached_release_ms).abs() > f32::EPSILON
//             || (sample_rate - self.cached_sample_rate).abs() > f32::EPSILON
//         {
//             self.coeff = Self::compute_coeff(release_ms, sample_rate);
//             self.cached_release_ms = release_ms;
//             self.cached_sample_rate = sample_rate;
//         }

//         let level = sample.abs();
//         if level > self.envelope {
//             self.envelope = level;
//         } else {
//             self.envelope += self.coeff * (level - self.envelope);
//         }

//         if !self.envelope.is_finite() {
//             self.envelope = 0.0;
//         }

//         let gain = if self.envelope >= threshold { 1.0 } else { 0.0 };
//         sample * gain
//     }

//     fn reset(&mut self) {
//         self.envelope = 0.0;
//     }

//     fn name(&self) -> &'static str { "Noise Gate" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::NoiseGate {
//             threshold: self.threshold,
//             release_ms: self.release_ms,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// --- 1. Gain ---

pub struct GainEffect {
    pub gain: f32,
}

impl GainEffect {
    pub fn new(gain: f32) -> Self {
        Self {
            gain: if gain.is_finite() { gain.clamp(0.0, 4.0) } else { 1.0 },
        }
    }
}

impl AudioEffect for GainEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let g = if self.gain.is_finite() { self.gain.clamp(0.0, 4.0) } else { 1.0 };
        (sanitize_sample(left) * g, sanitize_sample(right) * g)
    }

    fn reset(&mut self) {}
    fn name(&self) -> &'static str { "Gain" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Gain { gain: self.gain })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 2. Limiter ---

pub struct LimiterEffect {
    pub threshold: f32,
}

impl LimiterEffect {
    pub fn new(threshold: f32) -> Self {
        Self {
            threshold: if threshold.is_finite() {
                threshold.clamp(0.05, 1.0)
            } else {
                0.95
            },
        }
    }
}

impl AudioEffect for LimiterEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let t = if self.threshold.is_finite() {
            self.threshold.clamp(0.05, 1.0)
        } else {
            0.95
        };
        (
            sanitize_sample(left).clamp(-t, t),
            sanitize_sample(right).clamp(-t, t),
        )
    }

    fn reset(&mut self) {}
    fn name(&self) -> &'static str { "Limiter" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Limiter {
            threshold: self.threshold,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 3. Noise Gate ---

pub struct NoiseGateEffect {
    pub threshold: f32,
    pub release_ms: f32,
    envelope: StereoPair<f32>,
    sample_rate: f32,
    cached_release_ms: f32,
    cached_sample_rate: f32,
    coeff: f32,
}

impl NoiseGateEffect {
    pub fn new(threshold: f32, release_ms: f32) -> Self {
        Self::with_sample_rate(threshold, release_ms, 44100.0)
    }

    fn sanitize_release_ms(ms: f32) -> f32 {
        if ms.is_finite() { ms.clamp(5.0, 2000.0) } else { 80.0 }
    }

    fn sanitize_threshold(th: f32) -> f32 {
        if th.is_finite() { th.clamp(0.0, 0.5) } else { 0.02 }
    }

    fn sanitize_sample_rate(sr: f32) -> f32 {
        if sr.is_finite() && sr >= 8000.0 { sr.min(192000.0) } else { 44100.0 }
    }

    fn compute_coeff(release_ms: f32, sample_rate: f32) -> f32 {
        let release_samples = ((release_ms / 1000.0) * sample_rate).max(1.0);
        (1.0 - (-1.0 / release_samples).exp()).clamp(0.0, 1.0)
    }

    pub fn with_sample_rate(threshold: f32, release_ms: f32, sample_rate: f32) -> Self {
        let threshold = Self::sanitize_threshold(threshold);
        let release_ms = Self::sanitize_release_ms(release_ms);
        let sample_rate = Self::sanitize_sample_rate(sample_rate);
        let coeff = Self::compute_coeff(release_ms, sample_rate);

        Self {
            threshold,
            release_ms,
            envelope: StereoPair::splat(0.0),
            sample_rate,
            cached_release_ms: release_ms,
            cached_sample_rate: sample_rate,
            coeff,
        }
    }

    #[inline]
    fn step_channel(sample: f32, env: &mut f32, threshold: f32, coeff: f32) -> f32 {
        let s = sanitize_sample(sample);
        let level = s.abs();
        if level > *env {
            *env = level;
        } else {
            *env += coeff * (level - *env);
        }
        if !env.is_finite() {
            *env = 0.0;
        }
        let gain = if *env >= threshold { 1.0 } else { 0.0 };
        s * gain
    }
}

impl AudioEffect for NoiseGateEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let threshold = Self::sanitize_threshold(self.threshold);
        let release_ms = Self::sanitize_release_ms(self.release_ms);
        let sample_rate = Self::sanitize_sample_rate(self.sample_rate);

        if (release_ms - self.cached_release_ms).abs() > f32::EPSILON
            || (sample_rate - self.cached_sample_rate).abs() > f32::EPSILON
        {
            self.coeff = Self::compute_coeff(release_ms, sample_rate);
            self.cached_release_ms = release_ms;
            self.cached_sample_rate = sample_rate;
        }

        let coeff = self.coeff;
        let out_l = Self::step_channel(left, &mut self.envelope.l, threshold, coeff);
        let out_r = Self::step_channel(right, &mut self.envelope.r, threshold, coeff);
        (out_l, out_r)
    }

    fn reset(&mut self) {
        self.envelope.for_each_mut(|e| *e = 0.0);
    }

    fn name(&self) -> &'static str { "Noise Gate" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::NoiseGate {
            threshold: self.threshold,
            release_ms: self.release_ms,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 4. Low-Pass Filter ---

// pub struct LowPassFilter {
//     pub cutoff: f32,
//     prev_sample: f32,
// }

// impl LowPassFilter {
//     pub fn new(cutoff_factor: f32) -> Self {
//         Self {
//             cutoff: cutoff_factor.clamp(0.01, 1.0),
//             prev_sample: 0.0,
//         }
//     }
// }

// impl AudioEffect for LowPassFilter {
//     fn process(&mut self, sample: f32) -> f32 {
//         let alpha = self.cutoff.clamp(0.01, 1.0);
//         let output = self.prev_sample + alpha * (sample - self.prev_sample);
//         self.prev_sample = output;
//         output
//     }

//     fn reset(&mut self) {
//         self.prev_sample = 0.0;
//     }

//     fn name(&self) -> &'static str { "Low Pass Filter" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::LowPass {
//             cutoff: self.cutoff,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 5. High-Pass Filter ---

// pub struct HighPassFilter {
//     pub cutoff: f32,
//     prev_input: f32,
//     prev_output: f32,
// }

// impl HighPassFilter {
//     pub fn new(cutoff_factor: f32) -> Self {
//         Self {
//             cutoff: cutoff_factor.clamp(0.0, 0.99),
//             prev_input: 0.0,
//             prev_output: 0.0,
//         }
//     }
// }

// impl AudioEffect for HighPassFilter {
//     fn process(&mut self, sample: f32) -> f32 {
//         let alpha = self.cutoff.clamp(0.0, 0.99);
//         let output = alpha * (self.prev_output + sample - self.prev_input);
//         self.prev_input = sample;
//         self.prev_output = output;
//         output
//     }

//     fn reset(&mut self) {
//         self.prev_input = 0.0;
//         self.prev_output = 0.0;
//     }

//     fn name(&self) -> &'static str { "High Pass Filter" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::HighPass {
//             cutoff: self.cutoff,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 6. Delay ---

// pub struct DelayEffect {
//     buffer: Vec<f32>,
//     write_index: usize,
//     sample_rate: f32,
//     pub delay_ms: f32,
//     pub feedback: f32,
//     pub mix: f32,
// }

// impl DelayEffect {
//     pub fn new(delay_ms: f32, feedback: f32, mix: f32) -> Self {
//         Self::with_sample_rate(delay_ms, feedback, mix, 44100.0)
//     }

//     pub fn with_sample_rate(delay_ms: f32, feedback: f32, mix: f32, sample_rate: f32) -> Self {
//         let sample_rate = sample_rate.max(1.0);
//         let max_sec = 5.0;
//         let max_samples = ((sample_rate * max_sec) as usize).max(2);

//         Self {
//             buffer: vec![0.0; max_samples],
//             write_index: 0,
//             sample_rate,
//             delay_ms: delay_ms.clamp(1.0, 5000.0),
//             feedback: feedback.clamp(0.0, 0.95),
//             mix: mix.clamp(0.0, 1.0),
//         }
//     }
// }

// impl AudioEffect for DelayEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         let len = self.buffer.len();
//         if len < 2 {
//             return sample;
//         }

//         let delay_ms = self.delay_ms.clamp(1.0, 5000.0);
//         let feedback = self.feedback.clamp(0.0, 0.95);
//         let mix = self.mix.clamp(0.0, 1.0);

//         let target_delay_samples = ((delay_ms / 1000.0) * self.sample_rate) as usize;
//         let delay_samples = target_delay_samples.clamp(1, len - 1);

//         let read_index = (self.write_index + len - delay_samples) % len;
//         let delayed_sample = self.buffer[read_index];

//         let output = sample + delayed_sample * feedback;
//         self.buffer[self.write_index] = output;
//         self.write_index = (self.write_index + 1) % len;

//         sample * (1.0 - mix) + output * mix
//     }

//     fn reset(&mut self) {
//         self.buffer.fill(0.0);
//         self.write_index = 0;
//     }

//     fn name(&self) -> &'static str { "Delay" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Delay {
//             delay_ms: self.delay_ms,
//             feedback: self.feedback,
//             mix: self.mix,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// --- 4. Low-Pass Filter ---

pub struct LowPassFilter {
    pub cutoff: f32,
    prev_sample: StereoPair<f32>,
}

impl LowPassFilter {
    pub fn new(cutoff_factor: f32) -> Self {
        Self {
            cutoff: if cutoff_factor.is_finite() {
                cutoff_factor.clamp(0.01, 1.0)
            } else {
                0.5
            },
            prev_sample: StereoPair::splat(0.0),
        }
    }

    #[inline]
    fn step_channel(sample: f32, prev: &mut f32, alpha: f32) -> f32 {
        let s = sanitize_sample(sample);
        let p = sanitize_sample(*prev);
        let output = p + alpha * (s - p);
        *prev = sanitize_sample(output);
        *prev
    }
}

impl AudioEffect for LowPassFilter {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let alpha = if self.cutoff.is_finite() {
            self.cutoff.clamp(0.01, 1.0)
        } else {
            0.5
        };
        (
            Self::step_channel(left, &mut self.prev_sample.l, alpha),
            Self::step_channel(right, &mut self.prev_sample.r, alpha),
        )
    }

    fn reset(&mut self) {
        self.prev_sample.for_each_mut(|p| *p = 0.0);
    }

    fn name(&self) -> &'static str { "Low Pass Filter" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::LowPass {
            cutoff: self.cutoff,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 5. High-Pass Filter ---

pub struct HighPassFilter {
    pub cutoff: f32,
    prev_input: StereoPair<f32>,
    prev_output: StereoPair<f32>,
}

impl HighPassFilter {
    pub fn new(cutoff_factor: f32) -> Self {
        Self {
            cutoff: if cutoff_factor.is_finite() {
                cutoff_factor.clamp(0.0, 0.99)
            } else {
                0.5
            },
            prev_input: StereoPair::splat(0.0),
            prev_output: StereoPair::splat(0.0),
        }
    }

    #[inline]
    fn step_channel(sample: f32, prev_in: &mut f32, prev_out: &mut f32, alpha: f32) -> f32 {
        let s = sanitize_sample(sample);
        let pi = sanitize_sample(*prev_in);
        let po = sanitize_sample(*prev_out);
        let output = sanitize_sample(alpha * (po + s - pi));
        *prev_in = s;
        *prev_out = output;
        output
    }
}

impl AudioEffect for HighPassFilter {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let alpha = if self.cutoff.is_finite() {
            self.cutoff.clamp(0.0, 0.99)
        } else {
            0.5
        };
        (
            Self::step_channel(left, &mut self.prev_input.l, &mut self.prev_output.l, alpha),
            Self::step_channel(right, &mut self.prev_input.r, &mut self.prev_output.r, alpha),
        )
    }

    fn reset(&mut self) {
        self.prev_input.for_each_mut(|v| *v = 0.0);
        self.prev_output.for_each_mut(|v| *v = 0.0);
    }

    fn name(&self) -> &'static str { "High Pass Filter" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::HighPass {
            cutoff: self.cutoff,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 6. Delay ---

struct DelayChannelState {
    buffer: Vec<f32>,
    write_index: usize,
}

pub struct DelayEffect {
    ch: StereoPair<DelayChannelState>,
    sample_rate: f32,
    pub delay_ms: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl DelayEffect {
    pub fn new(delay_ms: f32, feedback: f32, mix: f32) -> Self {
        Self::with_sample_rate(delay_ms, feedback, mix, 44100.0)
    }

    pub fn with_sample_rate(delay_ms: f32, feedback: f32, mix: f32, sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            44100.0
        };
        let max_samples = ((sample_rate * 5.0) as usize).max(2);
        let make_state = || DelayChannelState {
            buffer: vec![0.0; max_samples],
            write_index: 0,
        };

        Self {
            ch: StereoPair {
                l: make_state(),
                r: make_state(),
            },
            sample_rate,
            delay_ms: if delay_ms.is_finite() { delay_ms.clamp(1.0, 5000.0) } else { 250.0 },
            feedback: if feedback.is_finite() { feedback.clamp(0.0, 0.95) } else { 0.4 },
            mix: if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.3 },
        }
    }

    #[inline]
    fn step_channel(
        state: &mut DelayChannelState,
        sample: f32,
        delay_samples: usize,
        feedback: f32,
        mix: f32,
        sample_rate: f32,
    ) -> f32 {
        let len = state.buffer.len();
        let s = sanitize_sample(sample);
        if len < 2 || !sample_rate.is_finite() {
            return s;
        }

        let d = delay_samples.clamp(1, len - 1);
        let read_index = (state.write_index + len - d) % len;
        let delayed_sample = sanitize_sample(state.buffer[read_index]);

        let output = sanitize_sample(s + delayed_sample * feedback);
        state.buffer[state.write_index] = output;
        state.write_index = (state.write_index + 1) % len;

        s * (1.0 - mix) + output * mix
    }
}

impl AudioEffect for DelayEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let delay_ms = if self.delay_ms.is_finite() {
            self.delay_ms.clamp(1.0, 5000.0)
        } else {
            250.0
        };
        let feedback = if self.feedback.is_finite() {
            self.feedback.clamp(0.0, 0.95)
        } else {
            0.4
        };
        let mix = if self.mix.is_finite() {
            self.mix.clamp(0.0, 1.0)
        } else {
            0.3
        };
        let delay_samples = ((delay_ms / 1000.0) * self.sample_rate) as usize;

        let out_l = Self::step_channel(
            &mut self.ch.l,
            left,
            delay_samples,
            feedback,
            mix,
            self.sample_rate,
        );
        let out_r = Self::step_channel(
            &mut self.ch.r,
            right,
            delay_samples,
            feedback,
            mix,
            self.sample_rate,
        );
        (out_l, out_r)
    }

    fn reset(&mut self) {
        self.ch.for_each_mut(|c| {
            c.buffer.fill(0.0);
            c.write_index = 0;
        });
    }

    fn name(&self) -> &'static str { "Delay" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Delay {
            delay_ms: self.delay_ms,
            feedback: self.feedback,
            mix: self.mix,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 7. Chorus ---

// pub struct ChorusEffect {
//     buffer: Vec<f32>,
//     write_index: usize,
//     phase: f32,
//     sample_rate: f32,
//     pub rate: f32,
//     pub depth_ms: f32,
//     pub mix: f32,
// }

// impl ChorusEffect {
//     pub fn new(rate: f32, depth_ms: f32, mix: f32) -> Self {
//         Self::with_sample_rate(rate, depth_ms, mix, 44100.0)
//     }

//     pub fn with_sample_rate(rate: f32, depth_ms: f32, mix: f32, sample_rate: f32) -> Self {
//         let sample_rate = sample_rate.max(1.0);
//         // Up to ~60ms max buffer for modulated chorus delay
//         let max_samples = ((sample_rate * 0.06) as usize).max(64);

//         Self {
//             buffer: vec![0.0; max_samples],
//             write_index: 0,
//             phase: 0.0,
//             sample_rate,
//             rate: rate.clamp(0.05, 10.0),
//             depth_ms: depth_ms.clamp(0.5, 25.0),
//             mix: mix.clamp(0.0, 1.0),
//         }
//     }
// }

// impl AudioEffect for ChorusEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         let len = self.buffer.len();
//         if len < 4 {
//             return sample;
//         }

//         let rate = self.rate.clamp(0.05, 10.0);
//         let depth_ms = self.depth_ms.clamp(0.5, 25.0);
//         let mix = self.mix.clamp(0.0, 1.0);

//         self.buffer[self.write_index] = sample;

//         let lfo = 0.5 * (1.0 + self.phase.sin()); // 0.0..=1.0
//         let base_ms = 12.0;
//         let mod_delay_samples =
//             (((base_ms + lfo * depth_ms) / 1000.0) * self.sample_rate).clamp(1.0, (len - 2) as f32);

//         let read_pos = (self.write_index as f32 + len as f32 - mod_delay_samples) % (len as f32);
//         let idx0 = read_pos as usize % len;
//         let idx1 = (idx0 + 1) % len;
//         let frac = read_pos - read_pos.floor();

//         let wet = self.buffer[idx0] * (1.0 - frac) + self.buffer[idx1] * frac;
//         self.write_index = (self.write_index + 1) % len;

//         self.phase += (2.0 * PI * rate) / self.sample_rate;
//         if self.phase >= 2.0 * PI {
//             self.phase -= 2.0 * PI;
//         }

//         sample * (1.0 - mix) + wet * mix
//     }

//     fn reset(&mut self) {
//         self.buffer.fill(0.0);
//         self.write_index = 0;
//         self.phase = 0.0;
//     }

//     fn name(&self) -> &'static str { "Chorus" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Chorus {
//             rate: self.rate,
//             depth_ms: self.depth_ms,
//             mix: self.mix,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 8. Varispeed ---

// pub struct VarispeedEffect {
//     buffer: Vec<f32>,
//     write_idx: usize,
//     read_idx: f32,
//     pub speed: f32,
// }

// impl VarispeedEffect {
//     pub fn new(speed: f32) -> Self {
//         let max_samples = 88200;
//         let clamped_speed = Self::sanitize_speed(speed);
//         Self {
//             buffer: vec![0.0; max_samples],
//             write_idx: 0,
//             read_idx: (max_samples as f32 - 4096.0).rem_euclid(max_samples as f32),
//             speed: clamped_speed,
//         }
//     }

//     fn sanitize_speed(speed: f32) -> f32 {
//         if speed.is_finite() {
//             speed.clamp(0.8, 1.25)
//         } else {
//             1.0
//         }
//     }
// }

// impl AudioEffect for VarispeedEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         let len = self.buffer.len();
//         if len < 4 {
//             return if sample.is_finite() { sample } else { 0.0 };
//         }

//         let input = if sample.is_finite() { sample } else { 0.0 };
//         let buf_len = len as f32;
//         let speed = Self::sanitize_speed(self.speed);
//         self.speed = speed;

//         self.buffer[self.write_idx] = input;
//         self.write_idx = (self.write_idx + 1) % len;

//         let read_wrapped = if self.read_idx.is_finite() {
//             self.read_idx.rem_euclid(buf_len)
//         } else {
//             ((self.write_idx as f32) - 4096.0).rem_euclid(buf_len)
//         };

//         let idx0 = (read_wrapped as usize) % len;
//         let idx1 = (idx0 + 1) % len;
//         let frac = (read_wrapped - read_wrapped.floor()).clamp(0.0, 1.0);

//         let output = self.buffer[idx0] * (1.0 - frac) + self.buffer[idx1] * frac;

//         let mut next_read = (read_wrapped + speed).rem_euclid(buf_len);
//         let write_f = self.write_idx as f32;
//         let distance = (write_f - next_read).rem_euclid(buf_len);
//         if distance < 512.0 || distance > buf_len - 512.0 {
//             next_read = (write_f - 4096.0).rem_euclid(buf_len);
//         }

//         self.read_idx = if next_read.is_finite() {
//             next_read
//         } else {
//             (write_f - 4096.0).rem_euclid(buf_len)
//         };

//         if output.is_finite() {
//             output
//         } else {
//             self.reset();
//             0.0
//         }
//     }

//     fn reset(&mut self) {
//         self.buffer.fill(0.0);
//         self.write_idx = 0;
//         let buf_len = self.buffer.len() as f32;
//         self.read_idx = (buf_len - 4096.0).max(0.0).rem_euclid(buf_len);
//     }

//     fn name(&self) -> &'static str { "Varispeed" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Varispeed { speed: self.speed })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 9. Ring Modulator ---

// pub struct RingModulator {
//     pub frequency: f32,
//     phase: f32,
//     sample_rate: f32,
// }

// impl RingModulator {
//     pub fn new(frequency: f32) -> Self {
//         Self::with_sample_rate(frequency, 44100.0)
//     }

//     pub fn with_sample_rate(frequency: f32, sample_rate: f32) -> Self {
//         Self {
//             frequency: frequency.clamp(5.0, 2000.0),
//             phase: 0.0,
//             sample_rate: sample_rate.max(1.0),
//         }
//     }
// }

// impl AudioEffect for RingModulator {
//     fn process(&mut self, sample: f32) -> f32 {
//         let freq = self.frequency.clamp(5.0, 2000.0);
//         let mod_wave = (2.0 * PI * self.phase).sin();

//         self.phase += freq / self.sample_rate;
//         if self.phase >= 1.0 {
//             self.phase %= 1.0;
//         }

//         sample * mod_wave
//     }

//     fn reset(&mut self) {
//         self.phase = 0.0;
//     }

//     fn name(&self) -> &'static str { "Ring Modulator" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::RingMod {
//             frequency: self.frequency,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// --- 7. Chorus ---

struct ChorusChannelState {
    buffer: Vec<f32>,
    write_index: usize,
}

pub struct ChorusEffect {
    ch: StereoPair<ChorusChannelState>,
    phase: f32,
    sample_rate: f32,
    pub rate: f32,
    pub depth_ms: f32,
    pub mix: f32,
}

impl ChorusEffect {
    pub fn new(rate: f32, depth_ms: f32, mix: f32) -> Self {
        Self::with_sample_rate(rate, depth_ms, mix, 44100.0)
    }

    pub fn with_sample_rate(rate: f32, depth_ms: f32, mix: f32, sample_rate: f32) -> Self {
        let sample_rate = if sample_rate.is_finite() && sample_rate >= 1.0 {
            sample_rate
        } else {
            44100.0
        };
        let max_samples = ((sample_rate * 0.06) as usize).max(64);
        let make_state = || ChorusChannelState {
            buffer: vec![0.0; max_samples],
            write_index: 0,
        };

        Self {
            ch: StereoPair {
                l: make_state(),
                r: make_state(),
            },
            phase: 0.0,
            sample_rate,
            rate: if rate.is_finite() { rate.clamp(0.05, 10.0) } else { 1.2 },
            depth_ms: if depth_ms.is_finite() { depth_ms.clamp(0.5, 25.0) } else { 4.0 },
            mix: if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.35 },
        }
    }

    #[inline]
    fn step_channel(
        state: &mut ChorusChannelState,
        sample: f32,
        mod_delay_samples: f32,
        mix: f32,
    ) -> f32 {
        let len = state.buffer.len();
        let s = sanitize_sample(sample);
        if len < 4 || !mod_delay_samples.is_finite() {
            return s;
        }

        state.buffer[state.write_index] = s;
        let read_pos = (state.write_index as f32 + len as f32 - mod_delay_samples) % (len as f32);
        let idx0 = read_pos as usize % len;
        let idx1 = (idx0 + 1) % len;
        let frac = (read_pos - read_pos.floor()).clamp(0.0, 1.0);

        let wet = sanitize_sample(state.buffer[idx0]) * (1.0 - frac)
            + sanitize_sample(state.buffer[idx1]) * frac;
        state.write_index = (state.write_index + 1) % len;

        s * (1.0 - mix) + wet * mix
    }
}

impl AudioEffect for ChorusEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let rate = if self.rate.is_finite() { self.rate.clamp(0.05, 10.0) } else { 1.2 };
        let depth_ms = if self.depth_ms.is_finite() {
            self.depth_ms.clamp(0.5, 25.0)
        } else {
            4.0
        };
        let mix = if self.mix.is_finite() { self.mix.clamp(0.0, 1.0) } else { 0.35 };

        if !self.phase.is_finite() {
            self.phase = 0.0;
        }

        let len = self.ch.l.buffer.len();
        let lfo = 0.5 * (1.0 + self.phase.sin());
        let mod_delay_samples = (((12.0 + lfo * depth_ms) / 1000.0) * self.sample_rate)
            .clamp(1.0, (len.max(3) - 2) as f32);

        let out_l = Self::step_channel(&mut self.ch.l, left, mod_delay_samples, mix);
        let out_r = Self::step_channel(&mut self.ch.r, right, mod_delay_samples, mix);

        self.phase += (2.0 * PI * rate) / self.sample_rate;
        if self.phase >= 2.0 * PI {
            self.phase %= 2.0 * PI;
        }

        (out_l, out_r)
    }

    fn reset(&mut self) {
        self.ch.for_each_mut(|c| {
            c.buffer.fill(0.0);
            c.write_index = 0;
        });
        self.phase = 0.0;
    }

    fn name(&self) -> &'static str { "Chorus" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Chorus {
            rate: self.rate,
            depth_ms: self.depth_ms,
            mix: self.mix,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 8. Varispeed ---

struct VarispeedChannelState {
    buffer: Vec<f32>,
    write_idx: usize,
    read_idx: f32,
}

pub struct VarispeedEffect {
    ch: StereoPair<VarispeedChannelState>,
    pub speed: f32,
}

impl VarispeedEffect {
    pub fn new(speed: f32) -> Self {
        let max_samples = 88200;
        let clamped_speed = Self::sanitize_speed(speed);
        let init_read = (max_samples as f32 - 4096.0).rem_euclid(max_samples as f32);
        let make_state = || VarispeedChannelState {
            buffer: vec![0.0; max_samples],
            write_idx: 0,
            read_idx: init_read,
        };

        Self {
            ch: StereoPair {
                l: make_state(),
                r: make_state(),
            },
            speed: clamped_speed,
        }
    }

    fn sanitize_speed(speed: f32) -> f32 {
        if speed.is_finite() { speed.clamp(0.8, 1.25) } else { 1.0 }
    }

    #[inline]
    fn step_channel(state: &mut VarispeedChannelState, sample: f32, speed: f32) -> f32 {
        let len = state.buffer.len();
        let input = sanitize_sample(sample);
        if len < 4 {
            return input;
        }

        let buf_len = len as f32;
        state.buffer[state.write_idx] = input;
        state.write_idx = (state.write_idx + 1) % len;

        let read_wrapped = if state.read_idx.is_finite() {
            state.read_idx.rem_euclid(buf_len)
        } else {
            ((state.write_idx as f32) - 4096.0).rem_euclid(buf_len)
        };

        let idx0 = (read_wrapped as usize) % len;
        let idx1 = (idx0 + 1) % len;
        let frac = (read_wrapped - read_wrapped.floor()).clamp(0.0, 1.0);

        let output = sanitize_sample(state.buffer[idx0]) * (1.0 - frac)
            + sanitize_sample(state.buffer[idx1]) * frac;

        let mut next_read = (read_wrapped + speed).rem_euclid(buf_len);
        let write_f = state.write_idx as f32;
        let distance = (write_f - next_read).rem_euclid(buf_len);
        if distance < 512.0 || distance > buf_len - 512.0 {
            next_read = (write_f - 4096.0).rem_euclid(buf_len);
        }

        state.read_idx = if next_read.is_finite() {
            next_read
        } else {
            (write_f - 4096.0).rem_euclid(buf_len)
        };

        if output.is_finite() {
            output
        } else {
            state.buffer.fill(0.0);
            state.write_idx = 0;
            state.read_idx = (buf_len - 4096.0).max(0.0).rem_euclid(buf_len);
            0.0
        }
    }
}

impl AudioEffect for VarispeedEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let speed = Self::sanitize_speed(self.speed);
        self.speed = speed;
        (
            Self::step_channel(&mut self.ch.l, left, speed),
            Self::step_channel(&mut self.ch.r, right, speed),
        )
    }

    fn reset(&mut self) {
        self.ch.for_each_mut(|c| {
            c.buffer.fill(0.0);
            c.write_idx = 0;
            let buf_len = c.buffer.len() as f32;
            c.read_idx = (buf_len - 4096.0).max(0.0).rem_euclid(buf_len);
        });
    }

    fn name(&self) -> &'static str { "Varispeed" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Varispeed { speed: self.speed })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 9. Ring Modulator ---

pub struct RingModulator {
    pub frequency: f32,
    phase: f32,
    sample_rate: f32,
}

impl RingModulator {
    pub fn new(frequency: f32) -> Self {
        Self::with_sample_rate(frequency, 44100.0)
    }

    pub fn with_sample_rate(frequency: f32, sample_rate: f32) -> Self {
        Self {
            frequency: if frequency.is_finite() {
                frequency.clamp(5.0, 2000.0)
            } else {
                40.0
            },
            phase: 0.0,
            sample_rate: if sample_rate.is_finite() && sample_rate >= 1.0 {
                sample_rate
            } else {
                44100.0
            },
        }
    }
}

impl AudioEffect for RingModulator {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let freq = if self.frequency.is_finite() {
            self.frequency.clamp(5.0, 2000.0)
        } else {
            40.0
        };
        if !self.phase.is_finite() {
            self.phase = 0.0;
        }

        let mod_wave = (2.0 * PI * self.phase).sin();
        self.phase += freq / self.sample_rate;
        if self.phase >= 1.0 {
            self.phase %= 1.0;
        }

        (sanitize_sample(left) * mod_wave, sanitize_sample(right) * mod_wave)
    }

    fn reset(&mut self) {
        self.phase = 0.0;
    }

    fn name(&self) -> &'static str { "Ring Modulator" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::RingMod {
            frequency: self.frequency,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 10. Bitcrusher ---
// pub struct BitcrusherEffect {
//     pub bit_depth: u32,
//     pub downsample_factor: usize,
//     pub bit_depth_f: f32,
//     pub downsample_f: f32,
//     counter: usize,
//     held_sample: f32,
// }

// impl BitcrusherEffect {
//     pub fn new(bit_depth: u32, downsample_factor: usize) -> Self {
//         let clamped_bits = bit_depth.clamp(2, 24);
//         let clamped_ds = downsample_factor.max(1);

//         Self {
//             bit_depth: clamped_bits,
//             downsample_factor: clamped_ds,
//             bit_depth_f: clamped_bits as f32,
//             downsample_f: clamped_ds as f32,
//             counter: 0,
//             held_sample: 0.0,
//         }
//     }

//     /// Syncs integer DSP fields from the continuous `f32` dial values.
//     pub fn sync_from_floats(&mut self) {
//         self.bit_depth_f = self.bit_depth_f.clamp(2.0, 24.0);
//         self.downsample_f = self.downsample_f.clamp(1.0, 32.0);
//         self.bit_depth = self.bit_depth_f.round().clamp(2.0, 24.0) as u32;
//         self.downsample_factor = self.downsample_f.round().clamp(1.0, 32.0) as usize;
//     }
// }

// impl AudioEffect for BitcrusherEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         // Keep integer parameters aligned if mutated via `bit_depth_f` / `downsample_f`
//         let bits = if (self.bit_depth_f - self.bit_depth as f32).abs() >= 0.5 {
//             self.bit_depth_f.round().clamp(2.0, 24.0) as u32
//         } else {
//             self.bit_depth.clamp(2, 24)
//         };

//         let downsample = if (self.downsample_f - self.downsample_factor as f32).abs() >= 0.5 {
//             self.downsample_f.round().clamp(1.0, 32.0) as usize
//         } else {
//             self.downsample_factor.max(1)
//         };

//         let step_size = 2.0 / (2.0_f32.powi(bits as i32));

//         if self.counter == 0 {
//             self.held_sample = (sample / step_size).round() * step_size;
//         }

//         self.counter = (self.counter + 1) % downsample;
//         self.held_sample
//     }

//     fn reset(&mut self) {
//         self.counter = 0;
//         self.held_sample = 0.0;
//     }

//     fn name(&self) -> &'static str { "Bit Crusher" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Bitcrusher {
//             bit_depth: self.bit_depth,
//             downsample_factor: self.downsample_factor,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 11. Tremolo ---

// pub struct TremoloEffect {
//     pub rate: f32,
//     pub depth: f32,
//     phase: f32,
//     sample_rate: f32,
// }

// impl TremoloEffect {
//     pub fn new(rate: f32, depth: f32) -> Self {
//         Self::with_sample_rate(rate, depth, 44100.0)
//     }

//     pub fn with_sample_rate(rate: f32, depth: f32, sample_rate: f32) -> Self {
//         Self {
//             rate: rate.clamp(0.0, 30.0),
//             depth: depth.clamp(0.0, 1.0),
//             phase: 0.0,
//             sample_rate: sample_rate.max(1.0),
//         }
//     }
// }

// impl AudioEffect for TremoloEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         let rate = self.rate.clamp(0.0, 30.0);
//         let depth = self.depth.clamp(0.0, 1.0);

//         self.phase += (2.0 * PI * rate) / self.sample_rate;
//         if self.phase >= 2.0 * PI {
//             self.phase -= 2.0 * PI;
//         }

//         let lfo = 1.0 - depth * (0.5 * (self.phase.sin() + 1.0));
//         sample * lfo
//     }

//     fn reset(&mut self) {
//         self.phase = 0.0;
//     }

//     fn name(&self) -> &'static str { "Tremolo" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Tremolo {
//             rate: self.rate,
//             depth: self.depth,
//         })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// // --- 12. Distortion ---

// pub struct DistortionEffect {
//     pub drive: f32,
// }

// impl DistortionEffect {
//     pub fn new(drive: f32) -> Self {
//         Self {
//             drive: drive.clamp(1.0, 50.0),
//         }
//     }
// }

// impl AudioEffect for DistortionEffect {
//     fn process(&mut self, sample: f32) -> f32 {
//         let drive = self.drive.clamp(1.0, 50.0);
//         (sample * drive).tanh() * 0.6
//     }

//     fn reset(&mut self) {}
//     fn name(&self) -> &'static str { "Distortion" }
//     fn to_config(&self) -> Option<EffectConfig> {
//         Some(EffectConfig::Distortion { drive: self.drive })
//     }
//     fn as_any_mut(&mut self) -> &mut dyn Any { self }
// }

// --- 10. Bitcrusher ---

struct BitcrusherChannelState {
    counter: usize,
    held_sample: f32,
}

pub struct BitcrusherEffect {
    pub bit_depth: u32,
    pub downsample_factor: usize,
    pub bit_depth_f: f32,
    pub downsample_f: f32,
    ch: StereoPair<BitcrusherChannelState>,
}

impl BitcrusherEffect {
    pub fn new(bit_depth: u32, downsample_factor: usize) -> Self {
        let clamped_bits = bit_depth.clamp(2, 24);
        let clamped_ds = downsample_factor.max(1);
        let make_state = || BitcrusherChannelState {
            counter: 0,
            held_sample: 0.0,
        };

        Self {
            bit_depth: clamped_bits,
            downsample_factor: clamped_ds,
            bit_depth_f: clamped_bits as f32,
            downsample_f: clamped_ds as f32,
            ch: StereoPair {
                l: make_state(),
                r: make_state(),
            },
        }
    }

    /// Syncs integer DSP fields from the continuous `f32` dial values.
    pub fn sync_from_floats(&mut self) {
        self.bit_depth_f = if self.bit_depth_f.is_finite() {
            self.bit_depth_f.clamp(2.0, 24.0)
        } else {
            8.0
        };
        self.downsample_f = if self.downsample_f.is_finite() {
            self.downsample_f.clamp(1.0, 32.0)
        } else {
            2.0
        };
        self.bit_depth = self.bit_depth_f.round().clamp(2.0, 24.0) as u32;
        self.downsample_factor = self.downsample_f.round().clamp(1.0, 32.0) as usize;
    }

    #[inline]
    fn step_channel(
        state: &mut BitcrusherChannelState,
        sample: f32,
        step_size: f32,
        downsample: usize,
    ) -> f32 {
        let s = sanitize_sample(sample);
        if state.counter == 0 {
            state.held_sample = (s / step_size).round() * step_size;
        }
        state.counter = (state.counter + 1) % downsample;
        sanitize_sample(state.held_sample)
    }
}

impl AudioEffect for BitcrusherEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let bits = if self.bit_depth_f.is_finite()
            && (self.bit_depth_f - self.bit_depth as f32).abs() >= 0.5
        {
            self.bit_depth_f.round().clamp(2.0, 24.0) as u32
        } else {
            self.bit_depth.clamp(2, 24)
        };

        let downsample = if self.downsample_f.is_finite()
            && (self.downsample_f - self.downsample_factor as f32).abs() >= 0.5
        {
            self.downsample_f.round().clamp(1.0, 32.0) as usize
        } else {
            self.downsample_factor.max(1)
        };

        let step_size = 2.0 / (2.0_f32.powi(bits as i32));

        (
            Self::step_channel(&mut self.ch.l, left, step_size, downsample),
            Self::step_channel(&mut self.ch.r, right, step_size, downsample),
        )
    }

    fn reset(&mut self) {
        self.ch.for_each_mut(|c| {
            c.counter = 0;
            c.held_sample = 0.0;
        });
    }

    fn name(&self) -> &'static str { "Bit Crusher" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Bitcrusher {
            bit_depth: self.bit_depth,
            downsample_factor: self.downsample_factor,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 11. Tremolo ---

pub struct TremoloEffect {
    pub rate: f32,
    pub depth: f32,
    phase: f32,
    sample_rate: f32,
}

impl TremoloEffect {
    pub fn new(rate: f32, depth: f32) -> Self {
        Self::with_sample_rate(rate, depth, 44100.0)
    }

    pub fn with_sample_rate(rate: f32, depth: f32, sample_rate: f32) -> Self {
        Self {
            rate: if rate.is_finite() { rate.clamp(0.0, 30.0) } else { 4.0 },
            depth: if depth.is_finite() { depth.clamp(0.0, 1.0) } else { 0.7 },
            phase: 0.0,
            sample_rate: if sample_rate.is_finite() && sample_rate >= 1.0 {
                sample_rate
            } else {
                44100.0
            },
        }
    }
}

impl AudioEffect for TremoloEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let rate = if self.rate.is_finite() { self.rate.clamp(0.0, 30.0) } else { 4.0 };
        let depth = if self.depth.is_finite() { self.depth.clamp(0.0, 1.0) } else { 0.7 };
        if !self.phase.is_finite() {
            self.phase = 0.0;
        }

        self.phase += (2.0 * PI * rate) / self.sample_rate;
        if self.phase >= 2.0 * PI {
            self.phase -= 2.0 * PI;
        }

        let lfo = 1.0 - depth * (0.5 * (self.phase.sin() + 1.0));
        (sanitize_sample(left) * lfo, sanitize_sample(right) * lfo)
    }

    fn reset(&mut self) {
        self.phase = 0.0;
    }

    fn name(&self) -> &'static str { "Tremolo" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Tremolo {
            rate: self.rate,
            depth: self.depth,
        })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

// --- 12. Distortion ---

pub struct DistortionEffect {
    pub drive: f32,
}

impl DistortionEffect {
    pub fn new(drive: f32) -> Self {
        Self {
            drive: if drive.is_finite() { drive.clamp(1.0, 50.0) } else { 5.0 },
        }
    }
}

impl AudioEffect for DistortionEffect {
    fn process_stereo(&mut self, (left, right): (f32, f32)) -> (f32, f32) {
        let drive = if self.drive.is_finite() {
            self.drive.clamp(1.0, 50.0)
        } else {
            5.0
        };
        (
            (sanitize_sample(left) * drive).tanh() * 0.6,
            (sanitize_sample(right) * drive).tanh() * 0.6,
        )
    }

    fn reset(&mut self) {}
    fn name(&self) -> &'static str { "Distortion" }
    fn to_config(&self) -> Option<EffectConfig> {
        Some(EffectConfig::Distortion { drive: self.drive })
    }
    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}