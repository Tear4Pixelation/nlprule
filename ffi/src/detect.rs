//! Which of a few languages a text is written in.

use whatlang::{Detector, Info, Lang};

/// The languages [whatlang] knows, with our codes. Khmer, Lithuanian and Malayalam included, although the apps leave
/// them out.
const KNOWN: &[(&str, Lang)] = &[
    ("ar", Lang::Ara),
    ("be", Lang::Bel),
    ("ca", Lang::Cat),
    ("da", Lang::Dan),
    ("de", Lang::Deu),
    ("el", Lang::Ell),
    ("en", Lang::Eng),
    ("eo", Lang::Epo),
    ("es", Lang::Spa),
    ("fa", Lang::Pes),
    ("fr", Lang::Fra),
    ("it", Lang::Ita),
    ("ja", Lang::Jpn),
    ("km", Lang::Khm),
    ("lt", Lang::Lit),
    ("ml", Lang::Mal),
    ("nl", Lang::Nld),
    ("pl", Lang::Pol),
    ("pt", Lang::Por),
    ("ro", Lang::Ron),
    ("ru", Lang::Rus),
    ("sk", Lang::Slk),
    ("sl", Lang::Slv),
    ("sr", Lang::Srp),
    ("sv", Lang::Swe),
    ("ta", Lang::Tam),
    ("tl", Lang::Tgl),
    ("uk", Lang::Ukr),
    ("zh", Lang::Cmn),
];

/// Languages which short texts in our languages are often mistaken for. They only count if they are a candidate.
const DISTRACTING: &[Lang] = &[
    Lang::Afr,
    Lang::Aka,
    Lang::Cat,
    Lang::Epo,
    Lang::Jav,
    Lang::Lat,
    Lang::Nob,
    Lang::Sna,
    Lang::Tgl,
    Lang::Tuk,
    Lang::Uzb,
    Lang::Zul,
];

/// Too few letters say nothing reliable.
const MINIMUM_LETTERS: usize = 12;
/// How sure (0 to 1) the choice between the candidates has to be.
const CONFIDENCE: f64 = 0.2;
/// The same if a candidate is a language [whatlang] does not know, which the text could be written in as well.
const CONFIDENCE_WITH_UNKNOWN: f64 = 0.6;
/// How sure it has to be that the text is in none of the candidates.
const FOREIGN_CONFIDENCE: f64 = 0.3;
/// How sure it has to be that a half of the text is in another candidate, so that the text is mixed.
const MIXED_CONFIDENCE: f64 = 0.7;

fn letters(text: &str) -> usize {
    text.chars().filter(|character| character.is_alphabetic()).count()
}

/// Whether a half of the text is clearly in another one of the languages than `whole`.
fn is_mixed(text: &str, languages: &[Lang], whole: Lang) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let (start, end) = words.split_at(words.len() / 2);
    [start.join(" "), end.join(" ")].iter().any(|half| {
        letters(half) >= MINIMUM_LETTERS
            && Detector::with_allowlist(languages.to_vec()).detect(half).map_or(false, |info| {
                info.lang() != whole && languages.contains(&info.lang()) && info.confidence() > MIXED_CONFIDENCE
            })
    })
}

/// Whether texts in `unknown`, a language [whatlang] does not know, look like `known`.
fn is_mistaken_for(unknown: &str, known: Lang) -> bool {
    match unknown {
        "ast" | "gl" => matches!(known, Lang::Spa | Lang::Por | Lang::Cat | Lang::Ita),
        "br" => matches!(known, Lang::Fra | Lang::Tgl),
        // it is written in Cyrillic as well
        "crh" => matches!(known, Lang::Rus | Lang::Ukr | Lang::Bel | Lang::Srp),
        _ => false,
    }
}

/// The language of a text out of `candidates` (codes separated by commas), or `None` if it is too short or not clear.
/// Asturian, Breton, Crimean Tatar, Galician, Irish and codes which do not exist are never returned.
pub fn detect(text: &str, candidates: &str) -> Option<&'static str> {
    if letters(text) < MINIMUM_LETTERS {
        return None;
    }
    let mut known = Vec::new();
    let mut unknown = Vec::new();
    for candidate in candidates.split(',').map(str::trim).filter(|candidate| !candidate.is_empty()) {
        match KNOWN.iter().find(|(code, _)| *code == candidate) {
            Some(entry) => known.push(*entry),
            None => unknown.push(candidate),
        }
    }
    let languages: Vec<Lang> = known.iter().map(|(_, language)| *language).collect();
    if languages.is_empty() {
        return None;
    }
    let ignored = DISTRACTING.iter().copied().filter(|language| !languages.contains(language)).collect();
    let of_all: Info = Detector::with_denylist(ignored).detect(text)?;
    let best: Info = Detector::with_allowlist(languages.clone()).detect(text)?;

    let same = of_all.lang() == best.lang();
    if !same && of_all.confidence() > FOREIGN_CONFIDENCE {
        return None;
    }
    if unknown.is_empty() {
        if best.confidence() < CONFIDENCE {
            return None;
        }
    } else if !same
        || of_all.confidence() < CONFIDENCE_WITH_UNKNOWN
        || unknown.iter().any(|unknown| is_mistaken_for(unknown, best.lang()))
    {
        return None;
    }
    if is_mixed(text, &languages, best.lang()) {
        return None;
    }
    // for a script of only one language, whatlang ignores the list
    known.iter().find(|(_, language)| *language == best.lang()).map(|(code, _)| *code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_pairs() {
        for (text, candidates, expected) in [
            ("Das Wetter ist heute wirklich schön.", "de,en", "de"),
            ("The weather is really nice today.", "de,en", "en"),
            ("Ich habe gestern ein neues Fahrrad gekauft.", "de,nl", "de"),
            ("Ik heb gisteren een nieuwe fiets gekocht.", "de,nl", "nl"),
            ("Mañana vamos a comprar un coche nuevo para la familia.", "es,pt", "es"),
            ("Amanhã vamos comprar um carro novo para a família.", "es,pt", "pt"),
            ("Jeg har købt en ny cykel til min datter i dag.", "da,sv", "da"),
            ("Jag har köpt en ny cykel till min dotter i dag.", "da,sv", "sv"),
            ("Вчора ми купили новий автомобіль для родини.", "ru,uk", "uk"),
            ("Вчера мы купили новый автомобиль для всей семьи.", "ru,uk", "ru"),
            ("Ο καιρός είναι πολύ ωραίος σήμερα.", "de,el", "el"),
        ] {
            assert_eq!(detect(text, candidates), Some(expected), "{}", text);
        }
    }

    #[test]
    fn short_texts_are_unclear() {
        for text in ["", "Hallo", "OK", "12.12.2026", "👍👍👍", "TODO: PDF", "https://a.b"] {
            assert_eq!(detect(text, "de,en"), None, "{}", text);
        }
    }

    #[test]
    fn mixed_texts() {
        // a few foreign words do not change the language
        assert_eq!(detect("Das Meeting über das neue Feature ist auf morgen verschoben worden.", "de,en"), Some("de"));
        assert_eq!(detect("The Kindergarten is closed today, so I have to stay at home.", "de,en"), Some("en"));
        assert_eq!(detect("Das russische Wort «привет» heißt auf Deutsch einfach «Hallo».", "de,ru"), Some("de"));
    }

    #[test]
    fn unclear_mixed_texts() {
        assert_eq!(detect("Das Wetter ist heute wirklich schön. The weather is really nice today.", "de,en"), None);
        // Known limit: a few distinctive foreign words in a short sentence can win, this is English.
        let short = "We had Kaffee und Kuchen with my grandparents in the garden yesterday.";
        assert_eq!(detect(short, "de,en"), Some("de"));
    }

    #[test]
    fn only_candidates() {
        assert_eq!(detect("Ο καιρός είναι πολύ ωραίος σήμερα.", "de,en"), None);
        assert_eq!(detect("Сегодня очень хорошая погода, пойдём гулять.", "de,en"), None);
        assert_eq!(detect("Demain, nous allons acheter une nouvelle voiture pour toute la famille.", "de,en"), None);
        assert_eq!(detect("Das Wetter ist heute wirklich schön.", ""), None);
        assert_eq!(detect("Das Wetter ist heute wirklich schön.", "xx,,"), None);
    }

    #[test]
    fn unknown_languages_are_not_mistaken() {
        let galician = "Mañá imos mercar un coche novo para toda a familia, porque o vello xa non funciona.";
        assert_eq!(detect(galician, "gl,es,pt"), None);
        assert_eq!(detect(galician, "gl"), None);
        assert_eq!(detect("Das Wetter ist heute wirklich schön, wir gehen spazieren.", "gl,de"), Some("de"));
    }

    /// Prints how many sentences of `data/tatoeba` are right and wrong in percent. The rest is unclear.
    #[test]
    #[ignore = "needs data/tatoeba"]
    fn statistics() {
        let all = "ar,ast,be,br,ca,crh,da,de,el,en,eo,es,fa,fr,gl,it,nl,pl,pt,ro,ru,sk,sl,sr,sv,ta,tl,uk";
        for (candidates, sources) in [
            ("de,en", "de,en,fr,nl"),
            ("de,nl", "de,nl,en"),
            ("es,pt", "es,pt,it"),
            ("da,sv", "da,sv,de"),
            ("sk,sl", "sk,sl,pl"),
            ("de,en,fr,es,it", "de,en,fr,es,it"),
            ("de,en,br,crh", "de,en,br,crh"),
            ("en,es,gl,ast", "en,es,gl,ast"),
            (all, all),
        ] {
            println!("candidates {}", candidates);
            for source in sources.split(',') {
                let sentences = std::fs::read_to_string(format!("../data/tatoeba/{}.txt", source)).unwrap();
                let mut line = format!("{:4}", source);
                for lengths in [0..40, 40..80, 80..1000] {
                    let found: Vec<_> = sentences
                        .lines()
                        .filter(|sentence| lengths.contains(&sentence.chars().count()))
                        .take(300)
                        .map(|sentence| detect(sentence, candidates))
                        .collect();
                    let percent = |count: usize| 100 * count / found.len().max(1);
                    let right = found.iter().filter(|code| **code == Some(source)).count();
                    let wrong = found.iter().flatten().count() - right;
                    line += &format!("   {:?}: {} / {}", lengths, percent(right), percent(wrong));
                }
                println!("{}", line);
            }
        }
    }
}
