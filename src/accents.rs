//! Accents off letters, so a word is typed with the plain keys of a
//! layout: `é` as `e`, `œ` as `oe`.

use std::borrow::Cow;

use unicode_normalization::char::decompose_canonical;
use unicode_normalization::UnicodeNormalization;

/// `word` without its accents. Cyrillic letters stay whole, as `й` and `ё`
/// have keys of their own, but lose the stress marks put over them.
pub fn strip(word: &str) -> Cow<'_, str> {
    if word.is_ascii() {
        return Cow::Borrowed(word);
    }
    let mut out = String::with_capacity(word.len());
    let mut chars = word.nfc().peekable();
    while let Some(c) = chars.next() {
        if mark(c) && out.ends_with(char::is_alphabetic) {
            continue;
        }
        let c = letter(c);
        if let Some(letters) = spelled(c) {
            let shouted = chars.peek().is_none_or(|next| !next.is_lowercase());
            out.push_str(&cased(letters, c.is_uppercase(), shouted));
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// The plain letter `c` is typed on: the first of those it is spelled as.
pub fn base(c: char) -> char {
    strip(c.encode_utf8(&mut [0; 4])).chars().next().unwrap_or(c)
}

/// Whether `word` holds an accent [`strip`] takes off.
pub fn any(word: &str) -> bool {
    !word.is_ascii() && !word.nfc().eq(strip(word).chars())
}

/// Whether two words are the same but for their accents.
pub fn same(a: &str, b: &str) -> bool {
    a == b || strip(a) == strip(b)
}

/// A combining accent; the marks other scripts spell with lie elsewhere.
pub fn mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}')
}

/// The letter under the accents of `c`, if that is all it adds to one.
fn letter(c: char) -> char {
    if !c.is_alphabetic() || matches!(c, '\u{400}'..='\u{52f}') {
        return c;
    }
    let (mut first, mut accents) = (None, true);
    decompose_canonical(c, |part| match first {
        None => first = Some(part),
        Some(_) => accents &= mark(part),
    });
    first.filter(|_| accents).unwrap_or(c)
}

/// How the Latin letters Unicode does not decompose are spelled plain.
fn spelled(c: char) -> Option<&'static str> {
    Some(match c {
        'æ' | 'Æ' => "ae",
        'œ' | 'Œ' => "oe",
        'ß' | 'ẞ' => "ss",
        'ø' | 'Ø' => "o",
        'ł' | 'Ł' => "l",
        'đ' | 'Đ' => "d",
        'ħ' | 'Ħ' => "h",
        'ŧ' | 'Ŧ' => "t",
        'ı' => "i",
        _ => return None,
    })
}

/// `letters` for a capital: all of them within capitals, else the first.
fn cased(letters: &str, capital: bool, shouted: bool) -> String {
    let (first, rest) = letters.split_at(1);
    match (capital, shouted) {
        (false, _) => letters.to_string(),
        (true, true) => letters.to_uppercase(),
        (true, false) => first.to_uppercase() + rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_letters_lose_their_accents() {
        for (word, plain) in [
            ("été", "ete"),
            ("Où", "Ou"),
            ("GARÇON", "GARCON"),
            ("señor", "senor"),
            ("Erdős", "Erdos"),
            ("Việt", "Viet"),
            ("e\u{301}te\u{301}", "ete"),
            ("l'été-là,", "l'ete-la,"),
        ] {
            assert_eq!(strip(word), plain);
        }
    }

    #[test]
    fn letters_without_a_decomposition_are_spelled_out() {
        for (word, plain) in [
            ("cœur", "coeur"),
            ("Œuvre", "Oeuvre"),
            ("ŒUVRE", "OEUVRE"),
            ("CHŒUR", "CHOEUR"),
            ("Æsop", "Aesop"),
            ("Straße", "Strasse"),
            ("Łódź", "Lodz"),
            ("Øre", "Ore"),
            ("Ħŧ", "Ht"),
            ("Ǽsir ǿ", "Aesir o"),
        ] {
            assert_eq!(strip(word), plain);
        }
    }

    #[test]
    fn cyrillic_letters_stay_but_not_their_stress() {
        for word in ["ёлка", "Йод", "їжак", "ўсё", "ќе"] {
            assert_eq!(strip(word), word);
        }
        assert_eq!(strip("за\u{301}мок"), "замок");
        assert_eq!(strip("и\u{306}од"), "йод", "composed, not cut to и");
    }

    #[test]
    fn what_is_no_accent_stays() {
        for word in
            ["plain", "", "«—»", "≠", "한글", "が", "हिन्दी", "€5", "\u{301}"]
        {
            assert_eq!(strip(word), word);
            assert!(!any(word), "{word}");
        }
    }

    #[test]
    fn letters_unicode_never_composes_hold_no_accent() {
        assert!(!any("ल\u{95c}का") && any("e\u{301}"));
    }

    #[test]
    fn words_are_the_same_but_for_accents() {
        assert!(any("où") && !any("ou"));
        assert!(same("où", "ou") && same("ou", "où") && same("où", "où"));
        assert!(!same("ou", "au") && !same("Ou", "où"));
    }

    #[test]
    fn a_base_is_one_letter() {
        assert_eq!((base('Ê'), base('œ'), base('č')), ('E', 'o', 'c'));
        assert_eq!((base('e'), base('й'), base('€')), ('e', 'й', '€'));
    }
}
