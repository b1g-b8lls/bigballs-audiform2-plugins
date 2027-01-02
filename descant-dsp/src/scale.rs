//! Scales, and how far a note moves to reach its harmony.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scale {
    Major,
    Minor,
    HarmonicMinor,
    Dorian,
    Mixolydian,
    /// No key: every note moves by the same major or perfect interval.
    FixedMajor,
    /// No key: every note moves by the same minor or perfect interval.
    FixedMinor,
}

pub const SCALES: [Scale; 7] =
    [Scale::Major, Scale::Minor, Scale::HarmonicMinor, Scale::Dorian, Scale::Mixolydian, Scale::FixedMajor, Scale::FixedMinor];

impl Scale {
    pub fn from_index(i: usize) -> Scale {
        SCALES[i.min(SCALES.len() - 1)]
    }

    pub fn is_fixed(self) -> bool {
        matches!(self, Scale::FixedMajor | Scale::FixedMinor)
    }

    /// Semitones of the seven degrees above the key note.
    pub fn degrees(self) -> [i32; 7] {
        match self {
            Scale::Major | Scale::FixedMajor => [0, 2, 4, 5, 7, 9, 11],
            Scale::Minor => [0, 2, 3, 5, 7, 8, 10],
            Scale::HarmonicMinor => [0, 2, 3, 5, 7, 8, 11],
            Scale::Dorian => [0, 2, 3, 5, 7, 9, 10],
            Scale::Mixolydian => [0, 2, 4, 5, 7, 9, 10],
            Scale::FixedMinor => [0, 2, 3, 5, 7, 8, 10],
        }
    }

    /// Semitones from MIDI `note` to the note `steps` scale steps away in
    /// `key` (0 is C). A note outside the scale counts as the scale note
    /// below it, so its harmony still lands in the key.
    pub fn shift(self, key: i32, note: i32, steps: i32) -> i32 {
        let deg = self.degrees();
        let at = |i: i32| deg[i.rem_euclid(7) as usize] + 12 * i.div_euclid(7);
        if steps == 0 {
            return 0;
        }
        if self.is_fixed() {
            // Down intervals mirror up ones: a third down is as wide as a third up.
            return if steps > 0 { at(steps) } else { -at(-steps) };
        }
        let pc = (note - key).rem_euclid(12);
        let d = (0..7).rev().find(|&i| deg[i] <= pc).unwrap_or(0) as i32;
        at(d + steps) - pc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirds_stay_in_key() {
        let s = Scale::Major;
        // C E G -> E G B, D F A -> F A C
        assert_eq!([60, 64, 67].map(|n| n + s.shift(0, n, 2)), [64, 67, 71]);
        assert_eq!([62, 65, 69].map(|n| n + s.shift(0, n, 2)), [65, 69, 72]);
        // A third and an octave down.
        assert_eq!([60, 64, 67].map(|n| n + s.shift(0, n, -2)), [57, 60, 64]);
        assert_eq!(s.shift(0, 61, 7), 11); // C sharp counts as C, lands on C
        assert_eq!(s.shift(0, 60, -7), -12);
        // F minor: F A♭ C -> A♭ C E♭
        assert_eq!([65, 68, 72].map(|n| n + Scale::Minor.shift(5, n, 2)), [68, 72, 75]);
    }

    #[test]
    fn every_harmony_of_every_note_is_in_the_scale() {
        for s in SCALES.into_iter().filter(|s| !s.is_fixed()) {
            for key in 0..12 {
                for n in 21..109 {
                    for st in (-9..=9).filter(|s| *s != 0) {
                        let t = (n + s.shift(key, n, st) - key).rem_euclid(12);
                        assert!(s.degrees().contains(&t));
                    }
                }
            }
        }
    }

    #[test]
    fn fixed_intervals_ignore_the_note() {
        for n in 40..80 {
            assert_eq!(Scale::FixedMajor.shift(3, n, 2), 4);
            assert_eq!(Scale::FixedMinor.shift(3, n, -2), -3);
            assert_eq!(Scale::FixedMajor.shift(3, n, -4), -7);
        }
    }
}
