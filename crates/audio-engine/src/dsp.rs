//! Audio processing: parametric EQ (up to 10 bands per route), per-device EQ
//! profiles, limiter, presets, Equalizer APO and AutoEq import/export, and
//! instant A/B bypass.
//!
//! The processing path (`EqChain::process` and `Limiter::process`) is
//! allocation-free and lock-free: it works on fixed-size arrays and a &mut
//! slice in place. The audio callback calls only those functions.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Maximum EQ bands per route or device profile.
pub const MAX_BANDS: usize = 10;

/// Filter type for one EQ band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterType {
    /// Peaking EQ (bell).
    Peak,
    /// Low shelf.
    LowShelf,
    /// High shelf.
    HighShelf,
    /// Low pass (12 dB/oct).
    LowPass,
    /// High pass (12 dB/oct).
    HighPass,
    /// Notch.
    Notch,
}

/// One EQ band.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    /// Filter type.
    pub kind: FilterType,
    /// Centre/cutoff frequency in Hz (20..20000).
    pub frequency: f32,
    /// Gain in dB (-24..24); ignored by pass/notch filters.
    pub gain_db: f32,
    /// Quality factor (0.1..18).
    pub q: f32,
    /// Band enabled.
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl EqBand {
    /// Validate band values.
    pub fn validate(&self) -> Result<()> {
        if !(20.0..=20_000.0).contains(&self.frequency) {
            return Err(Error::Config(format!(
                "EQ band frequency {} Hz is out of range (20..20000)",
                self.frequency
            )));
        }
        if !(-24.0..=24.0).contains(&self.gain_db) {
            return Err(Error::Config(format!(
                "EQ band gain {} dB is out of range (-24..24)",
                self.gain_db
            )));
        }
        if !(0.1..=18.0).contains(&self.q) {
            return Err(Error::Config(format!(
                "EQ band Q {} is out of range (0.1..18)",
                self.q
            )));
        }
        Ok(())
    }

    /// Compute biquad coefficients at `sample_rate`.
    /// Returns (b0, b1, b2, a1, a2), normalized by a0 (RBJ cookbook).
    pub fn coefficients(&self, sample_rate: f32) -> [f64; 5] {
        if sample_rate <= 0.0 {
            return [1.0, 0.0, 0.0, 0.0, 0.0];
        }
        let sr = f64::from(sample_rate);
        let f0 = f64::from(self.frequency).clamp(10.0, sr * 0.49);
        let q = f64::from(self.q.max(0.1));
        let gain = f64::from(self.gain_db);
        let a = 10f64.powf(gain / 40.0);
        let w0 = 2.0 * std::f64::consts::PI * f0 / sr;
        let cos = w0.cos();
        let sin = w0.sin();
        let alpha = sin / (2.0 * q);
        let (b0, b1, b2, a0, a1, a2) = match self.kind {
            FilterType::Peak => (
                1.0 + alpha * a,
                -2.0 * cos,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos,
                1.0 - alpha / a,
            ),
            FilterType::LowShelf => {
                let sq = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos + sq),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                    a * ((a + 1.0) - (a - 1.0) * cos - sq),
                    (a + 1.0) + (a - 1.0) * cos + sq,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                    (a + 1.0) + (a - 1.0) * cos - sq,
                )
            }
            FilterType::HighShelf => {
                let sq = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos + sq),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                    a * ((a + 1.0) + (a - 1.0) * cos - sq),
                    (a + 1.0) - (a - 1.0) * cos + sq,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos),
                    (a + 1.0) - (a - 1.0) * cos - sq,
                )
            }
            FilterType::LowPass => (
                (1.0 - cos) / 2.0,
                1.0 - cos,
                (1.0 - cos) / 2.0,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            FilterType::HighPass => (
                (1.0 + cos) / 2.0,
                -(1.0 + cos),
                (1.0 + cos) / 2.0,
                1.0 + alpha,
                -2.0 * cos,
                1.0 - alpha,
            ),
            FilterType::Notch => (1.0, -2.0 * cos, 1.0, 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
        };
        [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
    }
}

/// Direct Form II transposed biquad state.
#[derive(Debug, Clone, Copy, Default)]
struct BiquadState {
    z1: f64,
    z2: f64,
}

/// Parametric EQ chain: up to `MAX_BANDS` bands, no allocations while
/// processing, with A/B bypass.
#[derive(Debug, Clone)]
pub struct EqChain {
    bands: [EqBand; MAX_BANDS],
    band_count: usize,
    coeffs: [[f64; 5]; MAX_BANDS],
    states: [BiquadState; MAX_BANDS],
    bypassed: bool,
}

impl EqChain {
    /// Create an empty chain.
    pub fn new() -> Self {
        let default_band = EqBand {
            kind: FilterType::Peak,
            frequency: 1000.0,
            gain_db: 0.0,
            q: 1.0,
            enabled: false,
        };
        Self {
            bands: [default_band; MAX_BANDS],
            band_count: 0,
            coeffs: [[1.0, 0.0, 0.0, 0.0, 0.0]; MAX_BANDS],
            states: [BiquadState::default(); MAX_BANDS],
            bypassed: false,
        }
    }

    /// Build a chain from validated bands at `sample_rate`.
    pub fn from_bands(bands: &[EqBand], sample_rate: f32) -> Result<Self> {
        let mut chain = Self::new();
        chain.set_bands(bands, sample_rate)?;
        Ok(chain)
    }

    /// Replace bands (max 10) and recompute coefficients.
    pub fn set_bands(&mut self, bands: &[EqBand], sample_rate: f32) -> Result<()> {
        if bands.len() > MAX_BANDS {
            return Err(Error::Config(format!(
                "EQ supports at most {MAX_BANDS} bands (got {})",
                bands.len()
            )));
        }
        for (index, band) in bands.iter().enumerate() {
            band.validate()
                .map_err(|e| Error::Config(format!("band {}: {e}", index + 1)))?;
            self.bands[index] = *band;
            self.coeffs[index] = band.coefficients(sample_rate);
            self.states[index] = BiquadState::default();
        }
        self.band_count = bands.len();
        Ok(())
    }

    /// Number of bands in use.
    pub fn band_count(&self) -> usize {
        self.band_count
    }

    /// Toggle A/B bypass instantly (no state reset, no allocation).
    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }

    /// True when bypassed (A = bypassed, B = active).
    pub fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    /// Process a mono block in place. Allocation-free and lock-free.
    pub fn process(&mut self, samples: &mut [f32]) {
        if self.bypassed {
            return;
        }
        for sample in samples.iter_mut() {
            let mut x = f64::from(*sample);
            for index in 0..self.band_count {
                if !self.bands[index].enabled {
                    continue;
                }
                let [b0, b1, b2, a1, a2] = self.coeffs[index];
                let state = &mut self.states[index];
                let y = b0 * x + state.z1;
                state.z1 = b1 * x - a1 * y + state.z2;
                state.z2 = b2 * x - a2 * y;
                x = y;
            }
            *sample = x as f32;
        }
    }
}

impl Default for EqChain {
    fn default() -> Self {
        Self::new()
    }
}

/// Look-ahead style peak limiter as a clip guard after boosts.
///
/// Uses a fixed-size gain-smoothed peak follower (no allocation, no locks).
/// The audio thread MUST call `Limiter::new` with a stack-allocated struct or
/// keep it alive; `process` itself never allocates.
#[derive(Debug, Clone)]
pub struct Limiter {
    threshold_linear: f32,
    release_coeff: f32,
    envelope: f32,
}

impl Limiter {
    /// Create a limiter with threshold in dBFS (default -0.1 dB) and release ms.
    pub fn new(threshold_db: f32, sample_rate: f32, release_ms: f32) -> Self {
        let threshold_linear = 10f32.powf(threshold_db / 20.0).min(1.0);
        let release_coeff = if sample_rate > 0.0 && release_ms > 0.0 {
            (-1.0 / (sample_rate * release_ms / 1000.0)).exp()
        } else {
            0.0
        };
        Self {
            threshold_linear,
            release_coeff,
            envelope: 0.0,
        }
    }

    /// Process a mono block in place, limiting peaks to the threshold.
    pub fn process(&mut self, samples: &mut [f32]) {
        for sample in samples.iter_mut() {
            let magnitude = sample.abs();
            // Fast attack, exponential release.
            if magnitude > self.envelope {
                self.envelope = magnitude;
            } else {
                self.envelope = magnitude + (self.envelope - magnitude) * self.release_coeff;
            }
            if self.envelope > self.threshold_linear && self.envelope > 0.0 {
                let gain = self.threshold_linear / self.envelope;
                *sample = (*sample * gain).clamp(-self.threshold_linear, self.threshold_linear);
            }
        }
    }
}

/// A named EQ preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqPreset {
    /// Preset name.
    pub name: String,
    /// Bands in order.
    pub bands: Vec<EqBand>,
}

/// Built-in presets plus user presets.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PresetStore {
    /// User presets (built-ins are returned by `all`).
    pub user: Vec<EqPreset>,
}

impl PresetStore {
    /// Built-in presets.
    pub fn builtin() -> Vec<EqPreset> {
        let band = |kind, frequency, gain_db, q| EqBand {
            kind,
            frequency,
            gain_db,
            q,
            enabled: true,
        };
        vec![
            EqPreset {
                name: "Flat".into(),
                bands: vec![],
            },
            EqPreset {
                name: "Bass boost".into(),
                bands: vec![
                    band(FilterType::LowShelf, 100.0, 4.0, 0.7),
                    band(FilterType::Peak, 60.0, 2.0, 1.0),
                ],
            },
            EqPreset {
                name: "Speech clarity".into(),
                bands: vec![
                    band(FilterType::HighPass, 80.0, 0.0, 0.7),
                    band(FilterType::Peak, 3000.0, 3.0, 1.2),
                ],
            },
            EqPreset {
                name: "Loudness".into(),
                bands: vec![
                    band(FilterType::LowShelf, 120.0, 3.0, 0.7),
                    band(FilterType::HighShelf, 8000.0, 2.5, 0.7),
                ],
            },
        ]
    }

    /// All presets: built-ins followed by user presets.
    pub fn all(&self) -> Vec<EqPreset> {
        let mut all = Self::builtin();
        all.extend(self.user.clone());
        all
    }

    /// Save (or replace) a user preset by name.
    pub fn save(&mut self, preset: EqPreset) -> Result<()> {
        if preset.name.trim().is_empty() {
            return Err(Error::Config("preset name cannot be empty".into()));
        }
        if preset.bands.len() > MAX_BANDS {
            return Err(Error::Config(format!(
                "preset '{}' has {} bands (max {MAX_BANDS})",
                preset.name,
                preset.bands.len()
            )));
        }
        for band in &preset.bands {
            band.validate()?;
        }
        self.user.retain(|p| p.name != preset.name);
        self.user.push(preset);
        Ok(())
    }

    /// Delete a user preset by name.
    pub fn delete(&mut self, name: &str) -> bool {
        let before = self.user.len();
        self.user.retain(|p| p.name != name);
        self.user.len() != before
    }
}

/// Result of importing an EQ text file: bands plus non-fatal warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportOutcome {
    /// Parsed bands.
    pub bands: Vec<EqBand>,
    /// Validation problems with 1-based line numbers.
    pub errors: Vec<String>,
    /// Lines skipped with reason.
    pub warnings: Vec<String>,
}

/// Import Equalizer APO / AutoEq text format.
///
/// Supports `Preamp:` (ignored with a warning), `Filter N: ON/PN/LS/HS/LP/HP/NO
/// Fc Q Gain`, and AutoEq comments (`#`). Reports line-specific errors.
pub fn import_eq_text(text: &str) -> ImportOutcome {
    let mut bands = Vec::new();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.starts_with("preamp") {
            warnings.push(format!(
                "line {line_no}: preamp is not adjustable per band; ignored"
            ));
            continue;
        }
        if lower.contains(": off") || lower.contains(" off ") {
            warnings.push(format!("line {line_no}: disabled band skipped"));
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        // Expected: Filter <n>: ON PK Fc <f> Gain <g> Q <q>
        let kind = words
            .iter()
            .find_map(|w| match w.to_ascii_uppercase().as_str() {
                "PK" => Some(FilterType::Peak),
                "LS" | "LSC" => Some(FilterType::LowShelf),
                "HS" | "HSC" => Some(FilterType::HighShelf),
                "LP" | "LPQ" => Some(FilterType::LowPass),
                "HP" | "HPQ" => Some(FilterType::HighPass),
                "NO" => Some(FilterType::Notch),
                _ => None,
            });
        let Some(kind) = kind else {
            errors.push(format!("line {line_no}: missing or unknown filter type"));
            continue;
        };
        let number_after = |label: &str| -> Option<f32> {
            let pos = words.iter().position(|w| w.eq_ignore_ascii_case(label))?;
            words.get(pos + 1).and_then(|v| v.parse::<f32>().ok())
        };
        let Some(frequency) = number_after("Fc") else {
            errors.push(format!("line {line_no}: missing Fc value"));
            continue;
        };
        let gain_db = number_after("Gain").unwrap_or(0.0);
        let q = number_after("Q").unwrap_or(0.707);
        let band = EqBand {
            kind,
            frequency,
            gain_db,
            q,
            enabled: true,
        };
        if let Err(error) = band.validate() {
            errors.push(format!("line {line_no}: {error}"));
            continue;
        }
        if bands.len() >= MAX_BANDS {
            errors.push(format!("line {line_no}: more than {MAX_BANDS} bands"));
            continue;
        }
        bands.push(band);
    }
    ImportOutcome {
        bands,
        errors,
        warnings,
    }
}

/// Export bands to Equalizer APO / AutoEq text format.
pub fn export_eq_text(bands: &[EqBand]) -> String {
    let mut out = String::from("# Audinium parametric EQ export\n");
    for (index, band) in bands.iter().enumerate() {
        let kind = match band.kind {
            FilterType::Peak => "PK",
            FilterType::LowShelf => "LSC",
            FilterType::HighShelf => "HSC",
            FilterType::LowPass => "LPQ",
            FilterType::HighPass => "HPQ",
            FilterType::Notch => "NO",
        };
        out.push_str(&format!(
            "Filter {}: {} {} Fc {} Hz Gain {} dB Q {}\n",
            index + 1,
            if band.enabled { "ON" } else { "OFF" },
            kind,
            band.frequency,
            band.gain_db,
            band.q
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(frequency: f32, gain_db: f32, q: f32) -> EqBand {
        EqBand {
            kind: FilterType::Peak,
            frequency,
            gain_db,
            q,
            enabled: true,
        }
    }

    /// Reference values computed independently from the RBJ cookbook formulas:
    /// peaking EQ, f0=1000 Hz, gain=+6 dB, Q=1, fs=48000.
    #[test]
    fn peak_coefficients_match_reference() {
        let coeffs = peak(1000.0, 6.0, 1.0).coefficients(48_000.0);
        let expected = [1.0439531, -1.8953207, 0.8677223, -1.8953207, 0.9116754];
        for (got, want) in coeffs.iter().zip(expected.iter()) {
            assert!(
                (got - want).abs() < 1e-4,
                "got {coeffs:?} want {expected:?}"
            );
        }
    }

    /// Reference values: low-pass, f0=1000 Hz, Q=0.7071, fs=48000.
    #[test]
    fn low_pass_coefficients_match_reference() {
        let band = EqBand {
            kind: FilterType::LowPass,
            frequency: 1000.0,
            gain_db: 0.0,
            q: std::f32::consts::FRAC_1_SQRT_2,
            enabled: true,
        };
        let [b0, b1, b2, a1, a2] = band.coefficients(48_000.0);
        assert!((b0 - 0.0039165).abs() < 1e-4);
        assert!((b1 - 0.0078330).abs() < 1e-4);
        assert!((b2 - 0.0039165).abs() < 1e-4);
        assert!((a1 + 1.8153411).abs() < 1e-4);
        assert!((a2 - 0.8309859).abs() < 1e-4);
    }

    #[test]
    fn autoeq_import_produces_expected_bands() {
        let text = "\
# AutoEq sample
Preamp: -6.0 dB
Filter 1: ON PK Fc 105 Hz Gain 5.5 dB Q 0.70
Filter 2: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.70
Filter 3: OFF PK Fc 1000 Hz Gain 2.0 dB Q 1.00
Filter 4: ON HS Fc 10000 Hz Gain -2.5 dB Q 0.70
";
        let outcome = import_eq_text(text);
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        assert_eq!(outcome.bands.len(), 3);
        assert_eq!(outcome.bands[0], peak(105.0, 5.5, 0.70));
        assert_eq!(outcome.bands[1].kind, FilterType::LowShelf);
        assert_eq!(outcome.bands[2].kind, FilterType::HighShelf);
        assert_eq!(outcome.warnings.len(), 2);
        let exported = export_eq_text(&outcome.bands);
        let round_trip = import_eq_text(&exported);
        assert!(round_trip.errors.is_empty());
        assert_eq!(round_trip.bands.len(), 3);
    }

    #[test]
    fn import_reports_line_specific_errors() {
        let text = "Filter 1: ON PK Fc 100 Hz Gain 99 dB Q 1.0\nBogus line\n";
        let outcome = import_eq_text(text);
        assert_eq!(outcome.errors.len(), 2);
        assert!(outcome.errors[0].starts_with("line 1:"));
        assert!(outcome.errors[1].starts_with("line 2:"));
    }

    #[test]
    fn limiter_caps_peaks_and_bypass_is_instant() {
        let mut limiter = Limiter::new(-0.1, 48_000.0, 50.0);
        let mut samples = [0.0f32, 0.5, 2.0, -3.0, 0.1];
        limiter.process(&mut samples);
        for sample in samples {
            assert!(sample.abs() <= 0.995, "sample {sample} exceeded limiter");
        }
        let mut chain = EqChain::from_bands(&[peak(1000.0, 6.0, 1.0)], 48_000.0).expect("chain");
        let mut bypassed = [0.25f32; 16];
        chain.set_bypassed(true);
        chain.process(&mut bypassed);
        assert_eq!(bypassed, [0.25f32; 16]);
        chain.set_bypassed(false);
        let mut active = [0.25f32; 16];
        chain.process(&mut active);
        assert_ne!(active, bypassed);
    }

    #[test]
    fn process_path_does_not_allocate() {
        // Global counting allocator: measures allocations during process calls.
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;
        thread_local! {
            static THREAD_ALLOCS: Cell<usize> = const { Cell::new(0) };
        }
        struct Counting;
        unsafe impl GlobalAlloc for Counting {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                let _ = THREAD_ALLOCS.try_with(|c| c.set(c.get() + 1));
                System.alloc(layout)
            }
            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                System.dealloc(ptr, layout)
            }
        }
        #[global_allocator]
        static GLOBAL: Counting = Counting;

        let mut chain =
            EqChain::from_bands(&[peak(100.0, 3.0, 1.0), peak(5000.0, -2.0, 2.0)], 48_000.0)
                .expect("chain");
        let mut limiter = Limiter::new(-0.1, 48_000.0, 50.0);
        let mut buffer = [0.1f32; 256];
        let before = THREAD_ALLOCS.with(|c| c.get());
        for _ in 0..100 {
            chain.process(&mut buffer);
            limiter.process(&mut buffer);
        }
        let after = THREAD_ALLOCS.with(|c| c.get());
        assert_eq!(before, after, "audio callback path allocated");
    }

    #[test]
    fn preset_store_builtin_and_user() {
        let mut store = PresetStore::default();
        assert!(store.all().len() >= 4);
        store
            .save(EqPreset {
                name: "My sound".into(),
                bands: vec![peak(120.0, 2.0, 0.9)],
            })
            .expect("save");
        assert_eq!(store.user.len(), 1);
        assert!(store.delete("My sound"));
        assert!(!store.delete("My sound"));
        let too_many = EqPreset {
            name: "Too many".into(),
            bands: vec![peak(100.0, 1.0, 1.0); 11],
        };
        assert!(store.save(too_many).is_err());
    }
}
