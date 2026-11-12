use std::any::Any;

/*
TODO 

Update audio effects to allow for updating all fields publicly
Cleanup audio effects / add additional ones?

*/ 

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EffectTypeSelection {
    Gain,
    Limiter,
    LowPass,
    HighPass,
    Dc,
    Delay,
    Varispeed,
    RingMod,
    Bitcrusher,
    Tremolo,
    Distortion,
}

impl EffectTypeSelection {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Gain => "Gain",
            Self::Limiter => "Limiter",
            Self::LowPass => "Low-Pass Filter",
            Self::HighPass => "High-Pass Filter",
            Self::Dc => "DC Offset Remover",
            Self::Delay => "Delay Effect",
            Self::Varispeed => "Varispeed",
            Self::RingMod => "Ring Modulator",
            Self::Bitcrusher => "Bitcrusher",
            Self::Tremolo => "Tremolo",
            Self::Distortion => "Distortion / Overdrive",
        }
    }
}

/// 2. UI Configuration State holding slider values
#[derive(Clone, Copy)]
pub struct EffectConfigState {
    pub selected_type: EffectTypeSelection,
    pub gain_val: f32,
    pub limiter_val: f32,
    pub cutoff_val: f32,
    pub delay_ms: f32,
    pub delay_fb: f32,
    pub delay_mix: f32,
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
            selected_type: EffectTypeSelection::Gain,
            gain_val: 1.0,
            limiter_val: 0.95,
            cutoff_val: 0.5,
            delay_ms: 250.0,
            delay_fb: 0.4,
            delay_mix: 0.3,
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

/// Trait for audio effects (stateful or stateless DSP processing).
pub trait AudioEffect: Send + Sync {
    fn process(&mut self, sample: f32) -> f32;
    fn reset(&mut self);
    fn name(&self) -> &'static str;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

/// A standard Gain/Trim effect with safety clamping.
pub struct GainEffect {
    pub gain: f32,
}

impl GainEffect {
    pub fn new(gain: f32) -> Self { 
        Self {
            // Clamped between 0.0 and 4.0 (+12dB max boost)
            gain: gain.clamp(0.0, 4.0),
        }
    }
}

impl AudioEffect for GainEffect {
    fn process(&mut self, sample: f32) -> f32 {
        sample * self.gain
    }

    fn reset(&mut self) {}

    fn name(&self) -> &'static str { "Gain" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct LimiterEffect {
    pub threshold: f32,
}

impl LimiterEffect {
    pub fn new(threshold: f32) -> Self {
        Self {
            threshold: threshold.clamp(0.1, 1.0),
        }
    }
}

impl AudioEffect for LimiterEffect {
    fn process(&mut self, sample: f32) -> f32 {
        sample.clamp(-self.threshold, self.threshold)
    }

    fn reset(&mut self) {}

    fn name(&self) -> &'static str { "Limiter" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct LowPassFilter {
    alpha: f32,
    prev_sample: f32,
}

impl LowPassFilter {
    /// cutoff_factor ranges roughly from 0.0 (total mute) to 1.0 (no filtering)
    pub fn new(cutoff_factor: f32) -> Self {
        Self {
            alpha: cutoff_factor.clamp(0.01, 1.0),
            prev_sample: 0.0,
        }
    }
}

impl AudioEffect for LowPassFilter {
    fn process(&mut self, sample: f32) -> f32 {
        let output = self.prev_sample + self.alpha * (sample - self.prev_sample);
        self.prev_sample = output;
        output
    }

    fn reset(&mut self) {
        self.prev_sample = 0.0;
    }

    fn name(&self) -> &'static str { "Low Pass Filter" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct HighPassFilter {
    alpha: f32,
    prev_input: f32,
    prev_output: f32,
}

impl HighPassFilter {
    /// cutoff_factor ranges from 0.0 (passes everything) to near 1.0 (cuts almost everything)
    pub fn new(cutoff_factor: f32) -> Self {
        Self {
            alpha: cutoff_factor.clamp(0.0, 0.99),
            prev_input: 0.0,
            prev_output: 0.0,
        }
    }
}

impl AudioEffect for HighPassFilter {
    fn process(&mut self, sample: f32) -> f32 {
        let output = self.alpha * (self.prev_output + sample - self.prev_input);
        self.prev_input = sample;
        self.prev_output = output;
        output
    }

    fn reset(&mut self) {
        self.prev_input = 0.0;
        self.prev_output = 0.0;
    }

    fn name(&self) -> &'static str { "High Pass Filter" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct DcOffsetRemover {
    prev_sample: f32,
    prev_output: f32,
}

impl DcOffsetRemover {
    pub fn new() -> Self {
        Self {
            prev_sample: 0.0,
            prev_output: 0.0,
        }
    }
}

impl Default for DcOffsetRemover {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEffect for DcOffsetRemover {
    fn process(&mut self, sample: f32) -> f32 {
        let output = sample - self.prev_sample + 0.995 * self.prev_output;
        self.prev_sample = sample;
        self.prev_output = output;
        output
    }

    fn reset(&mut self) {
        self.prev_sample = 0.0;
        self.prev_output = 0.0;
    }

    fn name(&self) -> &'static str { "DC Offset" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct TremoloEffect {
    rate: f32, // Speed of the wobble (Hz)
    depth: f32, // Intensity (0.0 to 1.0)
    phase: f32,
    sample_rate: f32,
}

impl TremoloEffect {
    pub fn new(rate: f32, depth: f32) -> Self {
        Self::with_sample_rate(rate, depth, 44100.0)
    }

    pub fn with_sample_rate(rate: f32, depth: f32, sample_rate: f32) -> Self {
        Self {
            rate,
            depth: depth.clamp(0.0, 1.0),
            phase: 0.0,
            sample_rate: sample_rate.max(1.0),
        }
    }
}

impl AudioEffect for TremoloEffect {
    fn process(&mut self, sample: f32) -> f32 {
        self.phase += (2.0 * std::f32::consts::PI * self.rate) / self.sample_rate;
        if self.phase > 2.0 * std::f32::consts::PI {
            self.phase -= 2.0 * std::f32::consts::PI;
        }

        let lfo = 1.0 - self.depth * (0.5 * (self.phase.sin() + 1.0));
        sample * lfo
    }

    fn reset(&mut self) {
        self.phase = 0.0;
    }

    fn name(&self) -> &'static str { "Tremolo" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct DelayEffect {
    buffer: Vec<f32>,
    write_index: usize,
    sample_rate: f32,
    
    // Make these pub so your egui sliders can mutate them directly!
    pub delay_ms: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl DelayEffect {
    pub fn new(delay_ms: f32, feedback: f32, mix: f32) -> Self {
        Self::with_sample_rate(delay_ms, feedback, mix, 44100.0)
    }

    pub fn with_sample_rate(delay_ms: f32, feedback: f32, mix: f32, sample_rate: f32) -> Self {
        let sample_rate = sample_rate.max(1.0);
        
        // Preallocate a fixed maximum buffer (e.g., 5 seconds max) so the user 
        // can slide the delay up to 5000ms safely without reallocating or crashing.
        let max_sec = 5.0;
        let max_samples = (sample_rate * max_sec) as usize;

        Self {
            buffer: vec![0.0; max_samples],
            write_index: 0,
            sample_rate,
            delay_ms: delay_ms.clamp(1.0, 5000.0),
            feedback: feedback.clamp(0.0, 0.95),
            mix: mix.clamp(0.0, 1.0),
        }
    }
}

impl AudioEffect for DelayEffect {
    fn process(&mut self, sample: f32) -> f32 {
        let len = self.buffer.len();
        if len == 0 { return sample; }

        // Dynamically compute delay samples from our live slider `delay_ms`
        let target_delay_samples = ((self.delay_ms / 1000.0) * self.sample_rate) as usize;
        let delay_samples = target_delay_samples.clamp(1, len - 1);

        let read_index = (self.write_index + len - delay_samples) % len;
        let delayed_sample = self.buffer[read_index];

        let output = sample + delayed_sample * self.feedback;
        
        self.buffer[self.write_index] = output;
        self.write_index = (self.write_index + 1) % len;

        sample * (1.0 - self.mix) + output * self.mix
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_index = 0;
    }

    fn name(&self) -> &'static str { "Delay" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct BitcrusherEffect {
    bit_depth: u32,
    downsample_factor: usize,
    counter: usize,
    held_sample: f32,
    step_size: f32,
}

impl BitcrusherEffect {
    pub fn new(bit_depth: u32, downsample_factor: usize) -> Self {
        let bits = bit_depth.clamp(2, 24);
        let step_size = 2.0 / (2.0_f32.powi(bits as i32));
        Self {
            bit_depth: bits,
            downsample_factor: downsample_factor.max(1),
            counter: 0,
            held_sample: 0.0,
            step_size,
        }
    }
}

impl AudioEffect for BitcrusherEffect {
    fn process(&mut self, sample: f32) -> f32 {
        if self.counter == 0 {
            self.held_sample = (sample / self.step_size).round() * self.step_size;
        }

        self.counter = (self.counter + 1) % self.downsample_factor;
        self.held_sample
    }

    fn reset(&mut self) {
        self.counter = 0;
        self.held_sample = 0.0;
    }

    fn name(&self) -> &'static str { "Bit Crusher" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct VarispeedEffect {
    buffer: Vec<f32>,
    write_idx: usize,
    read_idx: f32,
    speed: f32,
}

impl VarispeedEffect {
    pub fn new(speed: f32) -> Self {
        let max_samples = 88200;
        let speed = speed.clamp(0.5, 2.0);
        
        Self {
            buffer: vec![0.0; max_samples],
            write_idx: 0,
            read_idx: 4000.0, 
            speed,
        }
    }
}

impl AudioEffect for VarispeedEffect {
    fn process(&mut self, sample: f32) -> f32 {
        let buf_len = self.buffer.len() as f32;

        self.buffer[self.write_idx] = sample;
        self.write_idx = (self.write_idx + 1) % self.buffer.len();

        let idx_i = self.read_idx as usize % self.buffer.len();
        let idx_f = self.read_idx - self.read_idx.floor();

        let next_idx = (idx_i + 1) % self.buffer.len();
        let s0 = self.buffer[idx_i];
        let s1 = self.buffer[next_idx];

        let output = s0 * (1.0 - idx_f) + s1 * idx_f;

        self.read_idx += self.speed;

        let write_f = self.write_idx as f32;
        let distance = (write_f - self.read_idx + buf_len) % buf_len;
        
        if distance < 1000.0 {
            self.read_idx = (write_f - 2000.0 + buf_len) % buf_len;
        } else if distance > buf_len - 1000.0 {
            self.read_idx = (write_f - 4000.0 + buf_len) % buf_len;
        }

        output
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_idx = 0;
        self.read_idx = 4000.0;
    }

    fn name(&self) -> &'static str { "Varispeed" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct RingModulator {
    frequency: f32,
    phase: f32,
    sample_rate: f32,
}

impl RingModulator {
    pub fn new(frequency: f32) -> Self {
        Self::with_sample_rate(frequency, 44100.0)
    }

    pub fn with_sample_rate(frequency: f32, sample_rate: f32) -> Self {
        Self {
            frequency: frequency.clamp(5.0, 500.0),
            phase: 0.0,
            sample_rate: sample_rate.max(1.0),
        }
    }
}

impl AudioEffect for RingModulator {
    fn process(&mut self, sample: f32) -> f32 {
        let mod_wave = (2.0 * std::f32::consts::PI * self.phase).sin();
        
        self.phase += self.frequency / self.sample_rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }

        sample * mod_wave
    }

    fn reset(&mut self) {
        self.phase = 0.0;
    }

    fn name(&self) -> &'static str { "Ring Modulator" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

pub struct DistortionEffect {
    drive: f32,
}

impl DistortionEffect {
    pub fn new(drive: f32) -> Self {
        Self {
            drive: drive.clamp(1.0, 50.0),
        }
    }
}

impl AudioEffect for DistortionEffect {
    fn process(&mut self, sample: f32) -> f32 {
        let boosted = sample * (self.drive * 2.0);
        let distorted = boosted.tanh();
        distorted * 0.6
    }

    fn reset(&mut self) {}

    fn name(&self) -> &'static str { "Distortion" }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}