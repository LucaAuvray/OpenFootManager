//! Fictional names built from syllables invented for this project.

use std::collections::HashSet;

use ofm_core::Rng;

struct Style {
    onsets: &'static [&'static str],
    vowels: &'static [&'static str],
    codas: &'static [&'static str],
}

const STYLES: [Style; 4] = [
    Style {
        onsets: &["b", "d", "l", "m", "n", "r", "s", "t", "v", "c"],
        vowels: &["a", "e", "i", "o", "ia"],
        codas: &["", "", "", "n", "r", "l", "s"],
    },
    Style {
        onsets: &["k", "g", "dr", "br", "t", "st", "h", "j", "w", "f"],
        vowels: &["a", "o", "u", "ei", "e"],
        codas: &["", "", "k", "rn", "st", "g", "ld"],
    },
    Style {
        onsets: &["z", "sh", "ch", "p", "f", "y", "x", "q", "l", "m"],
        vowels: &["a", "u", "i", "ao", "e", "ui"],
        codas: &["", "", "", "ng", "n"],
    },
    Style {
        onsets: &["v", "sk", "tr", "p", "l", "m", "kr", "n", "d", "z"],
        vowels: &["a", "e", "i", "y", "o", "u"],
        codas: &["", "", "v", "sk", "ts", "m", "r"],
    },
];

pub(crate) const STYLE_COUNT: u8 = STYLES.len() as u8;

/// A capitalized word of `syllables` syllables in the given style.
pub(crate) fn make_word(rng: &mut Rng, style: u8, syllables: u32) -> String {
    let s = &STYLES[usize::from(style)];
    let mut word = String::new();
    for _ in 0..syllables {
        word.push_str(rng.pick(s.onsets));
        word.push_str(rng.pick(s.vowels));
        word.push_str(rng.pick(s.codas));
    }
    word[..1].to_ascii_uppercase() + &word[1..]
}

/// Draws until the result is not taken; after 16 draws, appends a number. Records the result.
pub(crate) fn unique(
    rng: &mut Rng,
    taken: &mut HashSet<String>,
    mut draw: impl FnMut(&mut Rng) -> String,
) -> String {
    let mut word = draw(rng);
    for _ in 1..16 {
        if !taken.contains(&word) {
            break;
        }
        word = draw(rng);
    }
    let base = word.clone();
    let mut k = 2;
    while taken.contains(&word) {
        word = format!("{base} {k}");
        k += 1;
    }
    taken.insert(word.clone());
    word
}

/// A name of two or three syllables.
pub(crate) fn make_name(rng: &mut Rng, style: u8) -> String {
    let syllables = 2 + rng.below(2);
    make_word(rng, style, syllables)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ofm_core::Stream;

    fn rng() -> Rng {
        Rng::substream(1, Stream::WorldGen, 0)
    }

    #[test]
    fn unique_appends_a_number_when_draws_keep_colliding() {
        let (mut r, mut taken) = (rng(), HashSet::new());
        let names: Vec<_> = (0..3)
            .map(|_| unique(&mut r, &mut taken, |_| "Orvan".into()))
            .collect();
        assert_eq!(names, ["Orvan", "Orvan 2", "Orvan 3"]);
    }

    #[test]
    fn unique_draws_again_before_appending_a_number() {
        let (mut r, mut taken) = (rng(), HashSet::from(["Orvan".to_string()]));
        let mut draws = ["Orvan", "Orvan", "Belis"].into_iter();
        let name = unique(&mut r, &mut taken, |_| draws.next().unwrap().into());
        assert_eq!(name, "Belis");
        assert!(taken.contains("Belis"));
    }
}
