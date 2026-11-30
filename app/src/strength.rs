//! The strength setting's text, slider mapping and descriptions.
//! The calibration itself is the engine's [`inno_engine::strength`].

use std::sync::LazyLock;

pub use inno_engine::strength::{GREEDY_ELO, MAX_ELO, setting};

/// Fraction of the strength slider dedicated to the calibrated `0..=MAX_ELO`
/// range; the remaining tail steps through larger searches up to 32,768
/// simulations (`1,410+ Elo`).
pub const SLIDER_CALIBRATED_SPLIT: f32 = 0.82;

/// Simulation counts in the uncalibrated `1,410+` slider tail, above the
/// 4,096 that [`MAX_ELO`] already searches.
const HIGH_SIMS: &[usize] = &[6144, 8192, 12288, 16384, 24576, 32768];

/// One place the strength slider snaps to. No two stops play alike, so
/// moving the slider to another stop always changes the AI.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stop {
    /// None in the uncalibrated tail.
    elo: Option<u32>,
    sims: usize,
    temperature: f64,
    /// Where on the `0.0..=1.0` track it sits.
    pos: f32,
}

static STOPS: LazyLock<Vec<Stop>> = LazyLock::new(|| {
    let calibrated = inno_engine::strength::stops().into_iter().map(|elo| {
        let (sims, temperature) = setting(elo);
        Stop {
            elo: Some(elo),
            sims,
            temperature,
            pos: elo as f32 / MAX_ELO as f32 * SLIDER_CALIBRATED_SPLIT,
        }
    });
    let tail = HIGH_SIMS.iter().enumerate().map(|(i, &sims)| Stop {
        elo: None,
        sims,
        temperature: 0.0,
        pos: SLIDER_CALIBRATED_SPLIT
            + (i + 1) as f32 / HIGH_SIMS.len() as f32 * (1.0 - SLIDER_CALIBRATED_SPLIT),
    });
    calibrated.chain(tail).collect()
});

/// The stop playing exactly `(sims, temperature)`, or failing that (a
/// hand-set strength) the nearest one: by search size on a log scale, or by
/// policy sharpness `1 / (1 + temperature)`.
fn nearest(sims: usize, temperature: f64) -> usize {
    if let Some(i) = STOPS
        .iter()
        .position(|s| s.sims == sims && s.temperature == temperature)
    {
        return i;
    }
    let sharpness = |t: f64| {
        if t.is_finite() {
            1.0 / (1.0 + t.max(0.0))
        } else {
            0.0
        }
    };
    let distance = |s: &Stop| match (sims, s.sims) {
        (0, 0) => (sharpness(temperature) - sharpness(s.temperature)).abs(),
        (0, _) | (_, 0) => f64::INFINITY,
        (a, b) => ((a as f64).log2() - (b as f64).log2()).abs(),
    };
    (0..STOPS.len())
        .min_by(|&a, &b| distance(&STOPS[a]).total_cmp(&distance(&STOPS[b])))
        .unwrap_or(0)
}

fn unpack(stop: &Stop) -> (Option<u32>, usize, f64) {
    (stop.elo, stop.sims, stop.temperature)
}

/// The Elo to show for `elo`: the stop that plays the same, so values that
/// play alike (870 plays as 860) read as one.
pub fn label_elo(elo: u32) -> u32 {
    let (sims, temperature) = setting(elo);
    STOPS
        .iter()
        .find(|s| s.sims == sims && s.temperature == temperature)
        .and_then(|s| s.elo)
        .unwrap_or(elo)
}

/// Maps a slider position `t` in `0.0..=1.0` to the nearest stop's
/// `(elo, sims, temperature)`; `elo` is None in the tail above [`MAX_ELO`].
pub fn from_slider(t: f32) -> (Option<u32>, usize, f64) {
    let t = t.clamp(0.0, 1.0);
    let stop = STOPS
        .iter()
        .min_by(|a, b| (a.pos - t).abs().total_cmp(&(b.pos - t).abs()))
        .expect("the slider has stops");
    unpack(stop)
}

/// The stop `steps` away from the one nearest `(sims, temperature)`,
/// clamped to the ends: what the arrow keys move to.
pub fn step(sims: usize, temperature: f64, steps: isize) -> (Option<u32>, usize, f64) {
    let i = nearest(sims, temperature).saturating_add_signed(steps);
    unpack(&STOPS[i.min(STOPS.len() - 1)])
}

/// Where the stop nearest `(sims, temperature)` sits on the slider.
pub fn to_slider(sims: usize, temperature: f64) -> f32 {
    STOPS[nearest(sims, temperature)].pos
}

/// Reads an Elo for CLI `--elo`; empty keeps a hand-set strength.
#[cfg(not(target_arch = "wasm32"))]
pub fn parse_elo(text: &str) -> Result<Option<u32>, String> {
    let text = text.trim().replace(',', "");
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u32>() {
        Ok(elo) if elo <= MAX_ELO => Ok(Some(elo)),
        _ => Err(format!(
            "Enter a strength from 0 (random) to {MAX_ELO} Elo."
        )),
    }
}

/// Formats an integer with comma thousands separators (`1250` -> `"1,250"`).
pub fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Concise readout shown beside the AI strength slider.
pub fn readout(elo: Option<u32>, sims: usize, temperature: f64) -> String {
    match elo {
        Some(0) => "0 Elo · random".into(),
        Some(e) if sims == 0 && temperature <= 0.0 => {
            format!("{} Elo · greedy policy", commas(e as usize))
        }
        Some(e) if sims == 0 => {
            format!("{} Elo · policy (temp {temperature})", commas(e as usize))
        }
        Some(e) => format!("{} Elo · {} sims", commas(e as usize), commas(sims)),
        None if sims > setting(MAX_ELO).0 => {
            format!("1,410+ Elo · {} sims", commas(sims))
        }
        None => format!("custom · {}", describe(sims, temperature)),
    }
}

/// What the network AI plays at `sims` and `temperature`.
pub fn describe(sims: usize, temperature: f64) -> String {
    if sims > 0 {
        format!("searches {} simulations per move", commas(sims))
    } else if temperature.is_infinite() {
        "samples policy network at temperature inf (random)".into()
    } else {
        format!("samples policy network at temperature {temperature}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elo_field_accepts_the_scale_or_nothing() {
        assert_eq!(parse_elo(" 1,250 "), Ok(Some(1250)));
        assert_eq!(parse_elo(""), Ok(None));
        assert!(parse_elo("1411").is_err() && parse_elo("-5").is_err() && parse_elo("x").is_err());
        assert_eq!(describe(256, 0.0), "searches 256 simulations per move");
        assert_eq!(describe(0, 0.0), "samples policy network at temperature 0");
        assert_eq!(
            describe(0, 1.5),
            "samples policy network at temperature 1.5"
        );
    }

    #[test]
    fn slider_covers_calibrated_elo_and_high_simulation_tail() {
        assert_eq!(from_slider(0.0), (Some(0), 0, f64::INFINITY));
        assert_eq!(
            from_slider(SLIDER_CALIBRATED_SPLIT),
            (Some(MAX_ELO), 4096, 0.0)
        );
        assert_eq!(from_slider(1.0), (None, 32_768, 0.0));
        // Every stop plays stronger than the one before, so moving the slider
        // to another stop always changes the AI.
        for pair in STOPS.windows(2) {
            let (low, high) = (pair[0], pair[1]);
            assert!(low.pos < high.pos, "{low:?} then {high:?}");
            assert!(
                high.sims > low.sims
                    || (high.sims == low.sims && high.temperature < low.temperature),
                "{low:?} then {high:?}"
            );
        }
        // Each stop round-trips, and the arrow keys walk them one at a time.
        for (i, stop) in STOPS.iter().enumerate() {
            assert_eq!(
                from_slider(to_slider(stop.sims, stop.temperature)),
                unpack(stop)
            );
            if i + 1 < STOPS.len() {
                assert_eq!(step(stop.sims, stop.temperature, 1), unpack(&STOPS[i + 1]));
            }
        }
        assert_eq!(step(0, f64::INFINITY, -1), (Some(0), 0, f64::INFINITY));
        assert_eq!(step(32_768, 0.0, 1), (None, 32_768, 0.0));
        // Elo values that play alike read as the measured one.
        assert_eq!(label_elo(880), GREEDY_ELO);
        assert_eq!(label_elo(910), 940);
        assert_eq!(label_elo(1250), 1250);
        // A hand-set strength sits at the nearest stop.
        assert_eq!(STOPS[nearest(250, 0.0)].sims, 256);
        assert!(to_slider(16384, 0.0) > SLIDER_CALIBRATED_SPLIT);
        assert_eq!(readout(None, 16384, 0.0), "1,410+ Elo · 16,384 sims");
        assert_eq!(readout(Some(GREEDY_ELO), 0, 0.0), "860 Elo · greedy policy");
    }
}
