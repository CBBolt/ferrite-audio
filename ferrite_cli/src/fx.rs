//! Effect names, parameters and limits used by every `fx` command.

use audio_core::EffectConfig;

pub struct Param {
    pub name: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// Only whole numbers make sense.
    whole: bool,
    pub about: &'static str,
}

pub struct Effect {
    pub name: &'static str,
    pub params: &'static [Param],
}

const fn p(name: &'static str, min: f32, max: f32, default: f32, about: &'static str) -> Param {
    Param { name, min, max, default, whole: false, about }
}

const fn whole(name: &'static str, min: f32, max: f32, default: f32, about: &'static str) -> Param {
    Param { name, min, max, default, whole: true, about }
}

/// Limits match the ones `audio_core` enforces.
pub const EFFECTS: [Effect; 12] = [
    Effect { name: "gain", params: &[p("gain", 0.0, 4.0, 1.0, "level, 1 = unchanged")] },
    Effect { name: "limiter", params: &[p("threshold", 0.05, 1.0, 0.95, "peak ceiling")] },
    Effect {
        name: "gate",
        params: &[
            p("threshold", 0.0, 0.5, 0.02, "level below which sound is silenced"),
            p("release", 5.0, 2000.0, 80.0, "fade-out in ms"),
        ],
    },
    Effect { name: "lowpass", params: &[p("cutoff", 0.01, 1.0, 0.5, "lower = darker")] },
    Effect { name: "highpass", params: &[p("cutoff", 0.0, 0.99, 0.5, "higher = thinner")] },
    Effect {
        name: "delay",
        params: &[
            p("time", 1.0, 5000.0, 250.0, "ms between echoes"),
            p("feedback", 0.0, 0.95, 0.4, "how long echoes repeat"),
            p("mix", 0.0, 1.0, 0.3, "0 = dry, 1 = only echo"),
        ],
    },
    Effect {
        name: "chorus",
        params: &[
            p("rate", 0.05, 10.0, 1.2, "speed in Hz"),
            p("depth", 0.5, 25.0, 4.0, "width in ms"),
            p("mix", 0.0, 1.0, 0.35, "0 = dry, 1 = only chorus"),
        ],
    },
    Effect { name: "varispeed", params: &[p("speed", 0.8, 1.25, 1.0, "below 1 = deeper")] },
    Effect { name: "ringmod", params: &[p("freq", 5.0, 2000.0, 40.0, "Hz")] },
    Effect {
        name: "bitcrusher",
        params: &[
            whole("bits", 2.0, 24.0, 8.0, "lower = rougher"),
            whole("downsample", 1.0, 32.0, 2.0, "higher = rougher"),
        ],
    },
    Effect {
        name: "tremolo",
        params: &[
            p("rate", 0.0, 30.0, 4.0, "speed in Hz"),
            p("depth", 0.0, 1.0, 0.7, "strength"),
        ],
    },
    Effect { name: "distortion", params: &[p("drive", 1.0, 50.0, 5.0, "amount")] },
];

pub fn find(name: &str) -> Option<&'static Effect> {
    EFFECTS.iter().find(|fx| fx.name.eq_ignore_ascii_case(name))
}

impl Effect {
    pub fn defaults(&self) -> Vec<f32> {
        self.params.iter().map(|p| p.default).collect()
    }

    /// `delay time=250 feedback=0.4 mix=0.3`
    pub fn describe(&self, values: &[f32]) -> String {
        let mut text = self.name.to_string();
        for (param, value) in self.params.iter().zip(values) {
            // Rounded for display only; trailing zeros are dropped.
            let value = (value * 1000.0).round() / 1000.0;
            text.push_str(&format!(" {}={value}", param.name));
        }
        text
    }

    /// Applies user arguments on top of `values`. Values can be given in order
    /// (`300 0.5`), by name (`mix=0.5` or `mix 0.5`), or both.
    /// `values` is left untouched if anything is invalid.
    pub fn apply_args(&self, values: &mut [f32], args: &[&str]) -> Result<(), String> {
        let mut updated = values.to_vec();
        let mut next_position = 0;
        let mut args = args.iter();

        while let Some(arg) = args.next() {
            let (index, value) = if let Some((name, value)) = arg.split_once('=') {
                (self.param_index(name)?, value)
            } else if arg.parse::<f32>().is_ok() {
                next_position += 1;
                (next_position - 1, *arg)
            } else {
                let index = self.param_index(arg)?;
                let value = args
                    .next()
                    .ok_or_else(|| format!("Missing a value for '{arg}'."))?;
                (index, *value)
            };

            let param = self
                .params
                .get(index)
                .ok_or_else(|| format!("Too many values. {} takes: {}", self.name, self.usage()))?;
            let number = crate::args::number(param.name, value, param.min, param.max)?;
            if param.whole && number.fract() != 0.0 {
                return Err(format!("{} must be a whole number (got {value}).", param.name));
            }
            updated[index] = number;
        }

        values.copy_from_slice(&updated);
        Ok(())
    }

    fn param_index(&self, name: &str) -> Result<usize, String> {
        self.params
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("{} has no setting '{name}'. It takes: {}", self.name, self.usage()))
    }

    /// `time (1 to 5000), feedback (0 to 0.95)`
    pub fn usage(&self) -> String {
        self.params
            .iter()
            .map(|p| format!("{} ({} to {})", p.name, p.min, p.max))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// `values` must come from this effect (`defaults` or `from_config`).
    pub fn config(&self, values: &[f32]) -> EffectConfig {
        match (self.name, values) {
            ("gain", &[gain]) => EffectConfig::Gain { gain },
            ("limiter", &[threshold]) => EffectConfig::Limiter { threshold },
            ("gate", &[threshold, release_ms]) => EffectConfig::NoiseGate { threshold, release_ms },
            ("lowpass", &[cutoff]) => EffectConfig::LowPass { cutoff },
            ("highpass", &[cutoff]) => EffectConfig::HighPass { cutoff },
            ("delay", &[delay_ms, feedback, mix]) => EffectConfig::Delay { delay_ms, feedback, mix },
            ("chorus", &[rate, depth_ms, mix]) => EffectConfig::Chorus { rate, depth_ms, mix },
            ("varispeed", &[speed]) => EffectConfig::Varispeed { speed },
            ("ringmod", &[frequency]) => EffectConfig::RingMod { frequency },
            ("bitcrusher", &[bits, downsample]) => EffectConfig::Bitcrusher {
                bit_depth: bits as u32,
                downsample_factor: downsample as usize,
            },
            ("tremolo", &[rate, depth]) => EffectConfig::Tremolo { rate, depth },
            ("distortion", &[drive]) => EffectConfig::Distortion { drive },
            _ => unreachable!("EFFECTS and Effect::config disagree about '{}'", self.name),
        }
    }
}

/// The effect definition and current values behind a running effect's config.
pub fn from_config(config: &EffectConfig) -> (&'static Effect, Vec<f32>) {
    let (name, values) = match *config {
        EffectConfig::Gain { gain } => ("gain", vec![gain]),
        EffectConfig::Limiter { threshold } => ("limiter", vec![threshold]),
        EffectConfig::NoiseGate { threshold, release_ms } => ("gate", vec![threshold, release_ms]),
        EffectConfig::LowPass { cutoff } => ("lowpass", vec![cutoff]),
        EffectConfig::HighPass { cutoff } => ("highpass", vec![cutoff]),
        EffectConfig::Delay { delay_ms, feedback, mix } => ("delay", vec![delay_ms, feedback, mix]),
        EffectConfig::Chorus { rate, depth_ms, mix } => ("chorus", vec![rate, depth_ms, mix]),
        EffectConfig::Varispeed { speed } => ("varispeed", vec![speed]),
        EffectConfig::RingMod { frequency } => ("ringmod", vec![frequency]),
        EffectConfig::Bitcrusher { bit_depth, downsample_factor } => {
            ("bitcrusher", vec![bit_depth as f32, downsample_factor as f32])
        }
        EffectConfig::Tremolo { rate, depth } => ("tremolo", vec![rate, depth]),
        EffectConfig::Distortion { drive } => ("distortion", vec![drive]),
    };
    (find(name).expect("every EffectConfig is listed in EFFECTS"), values)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Also proves the limits here are not wider than the engine's: an effect
    /// built at either limit must report the same values back.
    #[test]
    fn every_effect_round_trips_at_its_limits() {
        for fx in &EFFECTS {
            for values in [
                fx.defaults(),
                fx.params.iter().map(|p| p.min).collect(),
                fx.params.iter().map(|p| p.max).collect(),
            ] {
                let built = fx.config(&values).into_effect().to_config().unwrap();
                let (found, reported) = from_config(&built);
                assert_eq!((found.name, reported), (fx.name, values));
            }
        }
    }

    #[test]
    fn values_can_be_positional_or_named() {
        let delay = find("Delay").unwrap();
        let mut v = delay.defaults();
        delay.apply_args(&mut v, &["300", "mix=0.5"]).unwrap();
        assert_eq!(v, [300.0, 0.4, 0.5]);
        delay.apply_args(&mut v, &["feedback", "0.1"]).unwrap();
        assert_eq!(v, [300.0, 0.1, 0.5]);
    }

    #[test]
    fn invalid_values_change_nothing() {
        let delay = find("delay").unwrap();
        for bad in [
            &["300", "2"][..],
            &["mix"],
            &["mix=loud"],
            &["nan"],
            &["speed=1"],
            &["1", "0", "0", "0"],
        ] {
            let mut v = delay.defaults();
            assert!(delay.apply_args(&mut v, bad).is_err(), "{bad:?}");
            assert_eq!(v, delay.defaults());
        }
        let crusher = find("bitcrusher").unwrap();
        assert!(crusher.apply_args(&mut crusher.defaults(), &["8.5"]).is_err());
    }

    #[test]
    fn readme_documents_every_effect() {
        let readme = include_str!("../readme.md");
        for fx in &EFFECTS {
            for p in fx.params {
                let row = format!("| `{}` | `{}` | {} to {} | {} |", fx.name, p.name, p.min, p.max, p.default);
                assert!(readme.contains(&row), "readme.md is missing: {row}");
            }
        }
    }
}
