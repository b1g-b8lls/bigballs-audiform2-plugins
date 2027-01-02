//! Guesses the key from the notes heard over the last several seconds.

/// How much each step of the octave belongs to a key, major then minor
/// (Krumhansl and Kessler's listening-test ratings, 1982).
const MAJOR: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

#[derive(Clone, Debug, Default)]
pub struct KeyFinder {
    chroma: [f32; 12],
    heard: f32,
}

impl KeyFinder {
    pub fn reset(&mut self) {
        *self = KeyFinder::default();
    }

    /// `seconds`: time since the last call.
    pub fn add(&mut self, weights: &[f32; 12], seconds: f32) {
        let keep = (-seconds / 12.0).exp();
        let total: f32 = weights.iter().sum();
        for (c, w) in self.chroma.iter_mut().zip(weights) {
            *c *= keep;
            if total > 0.0 {
                *c += w / total * seconds;
            }
        }
        self.heard = self.heard * keep + if total > 0.0 { seconds } else { 0.0 };
    }

    /// The likeliest key, 0..12 major from C, 12..24 minor; None until
    /// about two seconds of notes have been heard.
    pub fn best(&self) -> Option<u32> {
        if self.heard < 2.0 {
            return None;
        }
        let mut best = (f32::MIN, 0);
        for k in 0..24 {
            let profile = if k < 12 { &MAJOR } else { &MINOR };
            let r = correlation(&self.chroma, profile, k % 12);
            if r > best.0 {
                best = (r, k as u32);
            }
        }
        (best.0 > 0.4).then_some(best.1)
    }
}

fn correlation(chroma: &[f32; 12], profile: &[f32; 12], key: usize) -> f32 {
    let (ma, mb) = (chroma.iter().sum::<f32>() / 12.0, profile.iter().sum::<f32>() / 12.0);
    let (mut ab, mut aa, mut bb) = (0.0, 1e-12, 1e-12);
    for i in 0..12 {
        let (a, b) = (chroma[(i + key) % 12] - ma, profile[i] - mb);
        ab += a * b;
        aa += a * a;
        bb += b * b;
    }
    ab / (aa * bb).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cadence_names_its_key() {
        for (key, chords) in [(7, [[7, 11, 2], [0, 4, 7], [2, 6, 9], [7, 11, 2]]), (12 + 5, [[5, 8, 0], [10, 1, 5], [0, 4, 7], [5, 8, 0]])] {
            let mut k = KeyFinder::default();
            assert_eq!(k.best(), None);
            for c in chords {
                let mut w = [0.0; 12];
                c.iter().for_each(|&n: &usize| w[n] = 1.0);
                (0..100).for_each(|_| k.add(&w, 0.01));
            }
            assert_eq!(k.best(), Some(key));
        }
    }
}
