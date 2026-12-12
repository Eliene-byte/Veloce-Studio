//! Automatic beat detection: onset times from an amplitude envelope (`markers.detectBeats`).
//!
//! The caller supplies the envelope of the music (one amplitude per `bin_seconds`, e.g. the peak
//! data the waveform already holds) and gets the beat times back in seconds. The method is an
//! energy onset detector: the positive rise of the envelope into each bin (its novelty) is
//! compared with the mean novelty of the previous second, and local maxima above that adaptive
//! threshold are beats. Memory is one `f32` per bin and time is linear in the envelope length.

/// Novelty, after normalising the envelope to a peak of 1.0, below which nothing is a beat, so
/// the noise floor of silence never fires.
const FLOOR: f64 = 1e-3;

/// Beat times in seconds, ascending.
///
/// * `envelope`: amplitudes, one per bin (any non-negative scale; normalised internally).
/// * `bin_seconds`: duration of one bin; must be finite and positive.
/// * `sensitivity`: threshold as a multiple of the recent mean novelty (higher = fewer beats;
///   1.5 is a good default); clamped to `0.5..=4.0`.
/// * `min_gap_seconds`: a beat closer than this to the previous accepted beat is dropped.
///
/// Returns an empty list for silence, inputs shorter than three bins, or invalid parameters.
pub fn detect_beats(envelope: &[f32], bin_seconds: f64, sensitivity: f32, min_gap_seconds: f64) -> Vec<f64> {
    let peak = envelope.iter().copied().filter(|v| v.is_finite()).fold(0.0f32, f32::max);
    if envelope.len() < 3 || peak <= 0.0 || !bin_seconds.is_finite() || bin_seconds <= 0.0 {
        return Vec::new();
    }
    let scale = f64::from(peak).recip();
    // About one second of history per adaptive threshold.
    let window = ((1.0 / bin_seconds).round() as usize).clamp(4, 512);
    let multiple = f64::from(sensitivity.clamp(0.5, 4.0));
    let min_gap = if min_gap_seconds.is_finite() { min_gap_seconds.max(bin_seconds) } else { bin_seconds };

    // novelty[i]: how far the envelope rises into bin i (0 when it falls or is not finite).
    let mut novelty = vec![0.0f32; envelope.len()];
    for (i, pair) in envelope.windows(2).enumerate() {
        let rise = (f64::from(pair[1]) - f64::from(pair[0])) * scale;
        if rise.is_finite() && rise > 0.0 {
            novelty[i + 1] = rise as f32;
        }
    }

    let mut beats = Vec::new();
    let mut last: Option<f64> = None;
    // Sum of the novelty of the `window` bins before the current one.
    let mut past = 0.0f64;
    for (k, w) in novelty.windows(3).enumerate() {
        let i = k + 1;
        past += f64::from(w[0]);
        if k >= window {
            past -= f64::from(novelty[k - window]);
        }
        let span = i.min(window) as f64;
        let mean = (past / span).max(0.0);
        let value = w[1];
        let is_peak = value > 0.0 && value >= w[0] && value > w[2];
        if !is_peak || f64::from(value) <= multiple * mean + FLOOR {
            continue;
        }
        let t = i as f64 * bin_seconds;
        if last.is_some_and(|previous| t - previous < min_gap) {
            continue;
        }
        beats.push(t);
        last = Some(t);
    }
    beats
}

#[cfg(test)]
mod tests {
    use super::detect_beats;

    /// 6 s at 10 ms per bin: a quiet floor with one hit every `every` bins (never at bin 0).
    fn pulse_train(n: usize, every: usize) -> Vec<f32> {
        (0..n).map(|i| if i > 0 && i % every == 0 { 1.0 } else { 0.05 }).collect()
    }

    #[test]
    fn silence_has_no_beats() {
        assert!(detect_beats(&[0.0f32; 600], 0.01, 1.5, 0.25).is_empty());
    }

    #[test]
    fn pulse_train_gives_one_beat_per_hit() {
        let beats = detect_beats(&pulse_train(600, 50), 0.01, 1.5, 0.25);
        assert_eq!(beats.len(), 11);
        assert!((beats[0] - 0.5).abs() < 1e-6);
        assert!((beats[10] - 5.5).abs() < 1e-6);
        assert!(beats.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn min_gap_drops_double_triggers() {
        let mut e = [0.05f32; 200];
        e[50] = 1.0;
        e[52] = 1.0;
        let beats = detect_beats(&e, 0.01, 1.5, 0.25);
        assert_eq!(beats.len(), 1);
        assert!((beats[0] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn invalid_input_is_empty_not_a_panic() {
        assert!(detect_beats(&[0.0f32, 1.0], 0.01, 1.5, 0.25).is_empty());
        assert!(detect_beats(&pulse_train(600, 50), 0.0, 1.5, 0.25).is_empty());
        assert!(detect_beats(&pulse_train(600, 50), f64::NAN, 1.5, 0.25).is_empty());
        assert!(detect_beats(&[f32::NAN; 10], 0.01, 1.5, 0.25).is_empty());
    }
}
