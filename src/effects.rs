/// Trait for audio effects (stateful or stateless DSP processing).
pub trait AudioEffect: Send + Sync {
    fn process(&mut self, sample: f32) -> f32;
    fn reset(&mut self);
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
}

pub struct LimiterEffect {
    pub threshold: f32,
}

impl LimiterEffect {
    pub fn new(threshold: f32) -> Self {
        Self { threshold: threshold.clamp(0.1, 1.0) }
    }
}

impl AudioEffect for LimiterEffect {
    fn process(&mut self, sample: f32) -> f32 {
        sample.clamp(-self.threshold, self.threshold)
    }
    fn reset(&mut self) {}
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
        // Simple exponential smoothing formula
        let output = self.prev_sample + self.alpha * (sample - self.prev_sample);
        self.prev_sample = output;
        output
    }

    fn reset(&mut self) {
        self.prev_sample = 0.0;
    }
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

impl AudioEffect for DcOffsetRemover {
    fn process(&mut self, sample: f32) -> f32 {
        // Standard DC blocking filter formula (R = 0.995)
        let output = sample - self.prev_sample + 0.995 * self.prev_output;
        self.prev_sample = sample;
        self.prev_output = output;
        output
    }

    fn reset(&mut self) {
        self.prev_sample = 0.0;
        self.prev_output = 0.0;
    }
}

pub struct TremoloEffect {
    rate: f32, // Speed of the wobble
    depth: f32, // Intensity (0.0 to 1.0)
    phase: f32,
}

impl TremoloEffect {
    pub fn new(rate: f32, depth: f32) -> Self {
        Self {
            rate,
            depth: depth.clamp(0.0, 1.0),
            phase: 0.0,
        }
    }
}

impl AudioEffect for TremoloEffect {
    fn process(&mut self, sample: f32) -> f32 {
        // Assuming ~44100Hz sample rate for simple phase increment estimation
        self.phase += (2.0 * std::f32::consts::PI * self.rate) / 44100.0;
        if self.phase > 2.0 * std::f32::consts::PI {
            self.phase -= 2.0 * std::f32::consts::PI;
        }

        let lfo = 1.0 - self.depth * (0.5 * (self.phase.sin() + 1.0));
        sample * lfo
    }

    fn reset(&mut self) {
        self.phase = 0.0;
    }
}

pub struct DelayEffect {
    buffer: Vec<f32>,
    write_index: usize,
    delay_samples: usize,
    feedback: f32,
    mix: f32, // Wet/Dry mix (0.0 = dry only, 1.0 = wet only)
}

impl DelayEffect {
    /// delay_ms: duration of the echo in milliseconds (assuming ~44100Hz sample rate)
    /// feedback: amount of echo repeating (0.0 to < 1.0)
    /// mix: balance between original audio and echo (0.0 to 1.0)
    pub fn new(delay_ms: f32, feedback: f32, mix: f32) -> Self {
        let sample_rate = 44100.0;
        let delay_samples = ((delay_ms / 1000.0) * sample_rate) as usize;
        let max_samples = delay_samples.max(1);

        Self {
            buffer: vec![0.0; max_samples],
            write_index: 0,
            delay_samples: max_samples,
            feedback: feedback.clamp(0.0, 0.95), // Safety check to prevent infinite feedback explosion
            mix: mix.clamp(0.0, 1.0),
        }
    }
}

impl AudioEffect for DelayEffect {
    fn process(&mut self, sample: f32) -> f32 {
        let read_index = (self.write_index + self.buffer.len() - self.delay_samples) % self.buffer.len();
        let delayed_sample = self.buffer[read_index];

        // Mix input sample with the delayed echo plus feedback
        let output = sample + delayed_sample * self.feedback;
        
        // Write back into the delay line
        self.buffer[self.write_index] = sample + delayed_sample * self.feedback;
        self.write_index = (self.write_index + 1) % self.buffer.len();

        // Dry/Wet blend
        sample * (1.0 - self.mix) + output * self.mix
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_index = 0;
    }
}

pub struct BitcrusherEffect {
    bit_depth: u32, // e.g., 4 to 16 bits
    downsample_factor: usize, // e.g., 1 (none) to 8 (heavy crunch)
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
        // 1. Sample-rate reduction (Sample and Hold)
        if self.counter == 0 {
            // 2. Bit-depth reduction (Quantization)
            self.held_sample = (sample / self.step_size).round() * self.step_size;
        }

        self.counter = (self.counter + 1) % self.downsample_factor;
        self.held_sample
    }

    fn reset(&mut self) {
        self.counter = 0;
        self.held_sample = 0.0;
    }
}

pub struct VarispeedEffect {
    buffer: Vec<f32>,
    write_idx: usize,
    read_idx: f32,
    speed: f32, // 1.0 = normal, >1.0 = higher/faster, <1.0 = lower/slower
}

impl VarispeedEffect {
    /// speed: 0.5 (half speed/pitch) to 2.0 (double speed/pitch)
    pub fn new(speed: f32) -> Self {
        let max_samples = 44100; // 1 second buffer pool
        Self {
            buffer: vec![0.0; max_samples],
            write_idx: 0,
            read_idx: 0.0,
            speed: speed.clamp(0.25, 4.0),
        }
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.25, 4.0);
    }
}

impl AudioEffect for VarispeedEffect {
    fn process(&mut self, sample: f32) -> f32 {
        let buf_len = self.buffer.len() as f32;

        // 1. Write incoming sample to buffer
        self.buffer[self.write_idx] = sample;
        self.write_idx = (self.write_idx + 1) % self.buffer.len();

        // 2. Read with fractional interpolation
        let idx_i = self.read_idx as usize;
        let idx_f = self.read_idx - idx_i as f32;

        let next_idx = (idx_i + 1) % self.buffer.len();
        let s0 = self.buffer[idx_i];
        let s1 = self.buffer[next_idx];

        // Linear interpolation between the two closest samples
        let output = s0 * (1.0 - idx_f) + s1 * idx_f;

        // 3. Advance read pointer based on speed factor
        self.read_idx += self.speed;
        if self.read_idx >= buf_len {
            self.read_idx -= buf_len;
        }

        output
    }

    fn reset(&mut self) {
        self.buffer.fill(0.0);
        self.write_idx = 0;
        self.read_idx = 0.0;
    }
}