//! Spelled-out cardinal numbers to digits ("vingt et un" -> "21") for French and English.
//!
//! Pure text processing, no I/O. Numbers below 10 stay as words unless a unit
//! follows (or they carry a decimal part). Ordinals are never converted.

const NNBSP: char = '\u{202f}';

#[derive(Debug, Clone)]
struct Tok {
    text: String,
    is_word: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Zero,
    Unit(u64),
    Ten(u64),
    Tens(u64),
    Hundred,
    Scale(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tail {
    Start,
    Zero,
    Unit,
    Dix,
    Teen,
    Tens,
    Hundred,
    Scale,
}

#[derive(Debug, Clone, Copy)]
struct State {
    total: u64,
    cur: u64,
    tail: Tail,
    last_scale: u64,
    last_val: u64,
}

impl State {
    const fn new() -> Self {
        Self {
            total: 0,
            cur: 0,
            tail: Tail::Start,
            last_scale: 0,
            last_val: 0,
        }
    }

    fn value(&self) -> u64 {
        self.total.saturating_add(self.cur)
    }
}

struct Phrase {
    /// Index of the first token after the phrase.
    end: usize,
    value: u64,
    nwords: usize,
}

fn tokenize(text: &str) -> Vec<Tok> {
    let mut toks: Vec<Tok> = Vec::new();
    for c in text.chars() {
        let is_word = c.is_alphabetic();
        match toks.last_mut() {
            Some(t) if t.is_word == is_word => t.text.push(c),
            _ => toks.push(Tok {
                text: c.to_string(),
                is_word,
            }),
        }
    }
    toks
}

fn classify(w: &str, fr: bool) -> Option<Kind> {
    let k = if fr {
        match w {
            "zéro" | "zero" => Kind::Zero,
            "un" | "une" => Kind::Unit(1),
            "deux" => Kind::Unit(2),
            "trois" => Kind::Unit(3),
            "quatre" => Kind::Unit(4),
            "cinq" => Kind::Unit(5),
            "six" => Kind::Unit(6),
            "sept" => Kind::Unit(7),
            "huit" => Kind::Unit(8),
            "neuf" => Kind::Unit(9),
            "dix" => Kind::Ten(10),
            "onze" => Kind::Ten(11),
            "douze" => Kind::Ten(12),
            "treize" => Kind::Ten(13),
            "quatorze" => Kind::Ten(14),
            "quinze" => Kind::Ten(15),
            "seize" => Kind::Ten(16),
            "vingt" | "vingts" => Kind::Tens(20),
            "trente" => Kind::Tens(30),
            "quarante" => Kind::Tens(40),
            "cinquante" => Kind::Tens(50),
            "soixante" => Kind::Tens(60),
            "cent" | "cents" => Kind::Hundred,
            "mille" => Kind::Scale(1_000),
            "million" | "millions" => Kind::Scale(1_000_000),
            "milliard" | "milliards" => Kind::Scale(1_000_000_000),
            _ => return None,
        }
    } else {
        match w {
            "zero" => Kind::Zero,
            "one" => Kind::Unit(1),
            "two" => Kind::Unit(2),
            "three" => Kind::Unit(3),
            "four" => Kind::Unit(4),
            "five" => Kind::Unit(5),
            "six" => Kind::Unit(6),
            "seven" => Kind::Unit(7),
            "eight" => Kind::Unit(8),
            "nine" => Kind::Unit(9),
            "ten" => Kind::Ten(10),
            "eleven" => Kind::Ten(11),
            "twelve" => Kind::Ten(12),
            "thirteen" => Kind::Ten(13),
            "fourteen" => Kind::Ten(14),
            "fifteen" => Kind::Ten(15),
            "sixteen" => Kind::Ten(16),
            "seventeen" => Kind::Ten(17),
            "eighteen" => Kind::Ten(18),
            "nineteen" => Kind::Ten(19),
            "twenty" => Kind::Tens(20),
            "thirty" => Kind::Tens(30),
            "forty" => Kind::Tens(40),
            "fifty" => Kind::Tens(50),
            "sixty" => Kind::Tens(60),
            "seventy" => Kind::Tens(70),
            "eighty" => Kind::Tens(80),
            "ninety" => Kind::Tens(90),
            "hundred" => Kind::Hundred,
            "thousand" => Kind::Scale(1_000),
            "million" => Kind::Scale(1_000_000),
            "billion" => Kind::Scale(1_000_000_000),
            _ => return None,
        }
    };
    Some(k)
}

/// Feeds one number word to the grammar; `None` when it cannot extend the number.
fn step(st: State, k: Kind, fr: bool) -> Option<State> {
    let mut n = st;
    let open = matches!(st.tail, Tail::Start | Tail::Hundred | Tail::Scale);
    match k {
        Kind::Zero => {
            if st.tail != Tail::Start {
                return None;
            }
            n.tail = Tail::Zero;
        }
        Kind::Unit(u) => {
            if open || st.tail == Tail::Tens {
                n.cur = st.cur.checked_add(u)?;
                n.tail = Tail::Unit;
                n.last_val = u;
            } else if fr && st.tail == Tail::Dix && u >= 7 {
                n.cur = st.cur.checked_add(u)?;
                n.tail = Tail::Teen;
            } else {
                return None;
            }
        }
        Kind::Ten(v) => {
            let after_sixty_eighty = fr && st.tail == Tail::Tens && matches!(st.cur % 100, 60 | 80);
            if open || after_sixty_eighty {
                n.cur = st.cur.checked_add(v)?;
                n.tail = if fr && v == 10 { Tail::Dix } else { Tail::Teen };
            } else {
                return None;
            }
        }
        Kind::Tens(v) => {
            if open {
                n.cur = st.cur.checked_add(v)?;
                n.tail = Tail::Tens;
            } else if fr
                && v == 20
                && st.tail == Tail::Unit
                && st.last_val == 4
                && st.cur % 100 == 4
            {
                n.cur = st.cur.checked_add(76)?;
                n.tail = Tail::Tens;
            } else {
                return None;
            }
        }
        Kind::Hundred => {
            if st.tail == Tail::Unit && (1..=9).contains(&st.cur) {
                n.cur = st.cur.checked_mul(100)?;
                n.tail = Tail::Hundred;
            } else if fr && matches!(st.tail, Tail::Start | Tail::Scale) && st.cur == 0 {
                n.cur = 100;
                n.tail = Tail::Hundred;
            } else {
                return None;
            }
        }
        Kind::Scale(s) => {
            let order_ok = st.last_scale == 0 || s < st.last_scale;
            if fr
                && s == 1_000
                && st.cur == 0
                && matches!(st.tail, Tail::Start | Tail::Scale)
                && order_ok
            {
                n.total = st.total.checked_add(1_000)?;
            } else if st.cur > 0
                && matches!(
                    st.tail,
                    Tail::Unit | Tail::Dix | Tail::Teen | Tail::Tens | Tail::Hundred
                )
                && order_ok
            {
                n.total = st.total.checked_add(st.cur.checked_mul(s)?)?;
                n.cur = 0;
            } else {
                return None;
            }
            n.tail = Tail::Scale;
            n.last_scale = s;
        }
    }
    Some(n)
}

/// Whether the connector ("et"/"and") may sit between the current state and `next`.
fn connector_ok(st: State, next: Kind, fr: bool) -> bool {
    if fr {
        let tens_then_one = st.tail == Tail::Tens
            && matches!(st.cur % 100, 20 | 30 | 40 | 50 | 60)
            && matches!(next, Kind::Unit(1) | Kind::Ten(11));
        tens_then_one || (st.tail == Tail::Scale && next == Kind::Unit(1))
    } else {
        matches!(st.tail, Tail::Hundred | Tail::Scale)
            && matches!(next, Kind::Unit(_) | Kind::Ten(_) | Kind::Tens(_))
    }
}

fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{a0}' | NNBSP)
}

fn is_blank_sep(t: &Tok) -> bool {
    !t.is_word && !t.text.is_empty() && t.text.chars().all(is_blank)
}

/// A separator that may sit inside one number phrase: spaces or a single hyphen.
fn joins(sep: &Tok) -> bool {
    !sep.is_word && (sep.text == "-" || is_blank_sep(sep))
}

fn word_at(toks: &[Tok], i: usize) -> Option<&Tok> {
    toks.get(i).filter(|t| t.is_word)
}

fn lower_word(toks: &[Tok], i: usize) -> Option<String> {
    word_at(toks, i).map(|t| t.text.to_lowercase())
}

fn parse_phrase(toks: &[Tok], start: usize, fr: bool) -> Option<Phrase> {
    let connector = if fr { "et" } else { "and" };
    let mut st = State::new();
    let mut j = start;
    let mut end = None;
    let mut nwords = 0;
    while let Some(tok) = word_at(toks, j) {
        let w = tok.text.to_lowercase();
        if let Some(k) = classify(&w, fr) {
            match step(st, k, fr) {
                Some(n) => {
                    st = n;
                    nwords += 1;
                    end = Some(j + 1);
                }
                None => break,
            }
        } else if w == connector {
            let next = match (toks.get(j + 1), word_at(toks, j + 2)) {
                (Some(s1), Some(nw)) if joins(s1) => nw,
                _ => break,
            };
            let Some(k) = classify(&next.text.to_lowercase(), fr) else {
                break;
            };
            if !connector_ok(st, k, fr) {
                break;
            }
            match step(st, k, fr) {
                Some(n) => {
                    st = n;
                    nwords += 2;
                    end = Some(j + 3);
                    j += 2;
                }
                None => break,
            }
        } else {
            break;
        }
        match (toks.get(j + 1), word_at(toks, j + 2)) {
            (Some(sep), Some(_)) if joins(sep) => j += 2,
            _ => break,
        }
    }
    end.map(|end| Phrase {
        end,
        value: st.value(),
        nwords,
    })
}

fn format_int(v: u64, sep: &str) -> String {
    let digits = v.to_string();
    if v < 10_000 {
        return digits;
    }
    let len = digits.len();
    let mut out = String::with_capacity(len + len / 3 * sep.len());
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(c);
    }
    out
}

/// "pour cent" / "per cent" starting at word `i`; returns the index after "cent".
fn split_percent_end(toks: &[Tok], i: usize, fr: bool) -> Option<usize> {
    let first = if fr { "pour" } else { "per" };
    if lower_word(toks, i)? == first
        && toks.get(i + 1).is_some_and(is_blank_sep)
        && lower_word(toks, i + 2)? == "cent"
    {
        Some(i + 3)
    } else {
        None
    }
}

/// Does a unit (or a percent sign) directly follow the number ending before token `e`?
fn unit_follows(toks: &[Tok], e: usize, fr: bool) -> bool {
    let Some(sep) = toks.get(e) else {
        return false;
    };
    if sep.is_word {
        return false;
    }
    if sep.text.trim_start_matches(is_blank).starts_with('%') {
        return true;
    }
    if !is_blank_sep(sep) {
        return false;
    }
    let Some(w) = lower_word(toks, e + 1) else {
        return false;
    };
    let units: &[&str] = if fr {
        &[
            "euros", "euro", "dollars", "heures", "minutes", "secondes", "ans", "kilos", "km",
            "mètres",
        ]
    } else {
        &[
            "percent", "dollars", "euros", "hours", "minutes", "seconds", "years",
        ]
    };
    units.contains(&w.as_str()) || split_percent_end(toks, e + 1, fr).is_some()
}

/// Converts spelled-out cardinal numbers to digits. Only French (`fr*`) and
/// English (`en*`) are handled; any other language returns the text unchanged.
pub fn numbers_to_digits(text: &str, lang: &str) -> String {
    let lang = lang.to_lowercase();
    let fr = if lang.starts_with("fr") {
        true
    } else if lang.starts_with("en") {
        false
    } else {
        return text.to_string();
    };
    let (group_sep, dec_sep, dec_word) = if fr {
        (NNBSP.to_string(), ",", "virgule")
    } else {
        (",".to_string(), ".", "point")
    };
    let space_sep = |s: &Tok| joins(s) && s.text != "-";
    let toks = tokenize(text);
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < toks.len() {
        let tok = &toks[i];
        if !tok.is_word {
            out.push_str(&tok.text);
            i += 1;
            continue;
        }
        // "15 pour cent" / "15 percent" with digits already written.
        let prefix_digit = out
            .trim_end_matches(is_blank)
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_digit());
        if prefix_digit {
            let after = split_percent_end(&toks, i, fr).or_else(|| {
                (!fr && lower_word(&toks, i).as_deref() == Some("percent")).then_some(i + 1)
            });
            if let Some(next) = after {
                out.truncate(out.trim_end_matches(is_blank).len());
                if fr {
                    out.push(NNBSP);
                }
                out.push('%');
                i = next;
                continue;
            }
        }
        let Some(p) = parse_phrase(&toks, i, fr) else {
            out.push_str(&tok.text);
            i += 1;
            continue;
        };
        let mut end = p.end;
        let mut number = format_int(p.value, &group_sep);
        let mut decimal = false;
        // Decimal part: "<n> virgule <digits>" / "<n> point <digits>".
        if toks.get(end).is_some_and(space_sep)
            && lower_word(&toks, end + 1).as_deref() == Some(dec_word)
            && toks.get(end + 2).is_some_and(space_sep)
        {
            let mut pos = end + 3;
            let mut digits = String::new();
            let mut last_end = None;
            while let Some(dp) = parse_phrase(&toks, pos, fr) {
                let single = dp.nwords == 1 && dp.value < 10;
                digits.push_str(&dp.value.to_string());
                last_end = Some(dp.end);
                if !single {
                    break;
                }
                match (toks.get(dp.end), word_at(&toks, dp.end + 1)) {
                    (Some(s), Some(_)) if space_sep(s) => pos = dp.end + 1,
                    _ => break,
                }
            }
            if let Some(le) = last_end {
                number.push_str(dec_sep);
                number.push_str(&digits);
                end = le;
                decimal = true;
            }
        }
        if decimal || p.value >= 10 || unit_follows(&toks, end, fr) {
            out.push_str(&number);
        } else {
            for t in &toks[i..end] {
                out.push_str(&t.text);
            }
        }
        i = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::numbers_to_digits as conv;

    fn fr(s: &str) -> String {
        conv(s, "fr")
    }
    fn en(s: &str) -> String {
        conv(s, "en")
    }

    #[test]
    fn fr_small_numbers_stay_words() {
        assert_eq!(fr("deux personnes"), "deux personnes");
        assert_eq!(fr("J'ai un chat et une idée"), "J'ai un chat et une idée");
        assert_eq!(fr("deux et trois"), "deux et trois");
        assert_eq!(fr("zéro"), "zéro");
    }

    #[test]
    fn fr_basic_and_et() {
        assert_eq!(fr("j'ai vingt et un ans"), "j'ai 21 ans");
        assert_eq!(fr("soixante et onze"), "71");
        assert_eq!(fr("trente-deux"), "32");
        assert_eq!(fr("dix-sept"), "17");
        assert_eq!(fr("seize"), "16");
    }

    #[test]
    fn fr_eighties_and_nineties() {
        assert_eq!(fr("quatre-vingts euros"), "80 euros");
        assert_eq!(fr("quatre vingt un"), "81");
        assert_eq!(fr("soixante-dix-sept"), "77");
        assert_eq!(fr("quatre-vingt-dix-neuf"), "99");
        assert_eq!(fr("quatre-vingt-onze"), "91");
    }

    #[test]
    fn fr_hundreds_thousands() {
        assert_eq!(fr("cent un"), "101");
        assert_eq!(fr("deux cents"), "200");
        assert_eq!(fr("mille deux cents"), "1200");
        assert_eq!(fr("deux mille vingt-six"), "2026");
        assert_eq!(fr("quarante mille"), "40\u{202f}000");
        assert_eq!(fr("un million deux cent mille"), "1\u{202f}200\u{202f}000");
        assert_eq!(fr("mille neuf cent quatre-vingt-dix-neuf"), "1999");
    }

    #[test]
    fn fr_units_and_article() {
        assert_eq!(fr("un euro"), "1 euro");
        assert_eq!(fr("trois heures"), "3 heures");
        assert_eq!(fr("cinq km"), "5 km");
        assert_eq!(fr("une personne"), "une personne");
    }

    #[test]
    fn fr_percent() {
        assert_eq!(fr("quinze pour cent"), "15\u{202f}%");
        assert_eq!(fr("Deux pour cent."), "2\u{202f}%.");
        assert_eq!(fr("cent pour cent"), "100\u{202f}%");
        assert_eq!(fr("50 pour cent"), "50\u{202f}%");
        assert_eq!(fr("cinq %"), "5 %");
    }

    #[test]
    fn fr_decimals() {
        assert_eq!(fr("deux virgule cinq"), "2,5");
        assert_eq!(fr("zéro virgule zéro cinq"), "0,05");
        assert_eq!(fr("trois virgule quatorze"), "3,14");
        assert_eq!(fr("deux virgule cinq pour cent"), "2,5\u{202f}%");
    }

    #[test]
    fn fr_punctuation_and_case() {
        assert_eq!(fr("Vingt personnes."), "20 personnes.");
        assert_eq!(
            fr("Il a dix, vingt et trente ans."),
            "Il a 10, 20 et 30 ans."
        );
        assert_eq!(fr("QUARANTE-DEUX !"), "42 !");
        assert_eq!(fr("Il a 5 ans et vingt chats"), "Il a 5 ans et 20 chats");
    }

    #[test]
    fn fr_ordinals_untouched() {
        assert_eq!(fr("le premier et le deuxième"), "le premier et le deuxième");
    }

    #[test]
    fn en_basic() {
        assert_eq!(en("I have two apples"), "I have two apples");
        assert_eq!(en("one idea"), "one idea");
        assert_eq!(en("ten"), "10");
        assert_eq!(en("twenty-one"), "21");
        assert_eq!(en("ninety nine"), "99");
        assert_eq!(en("two and three"), "two and three");
        assert_eq!(en("twelve, thirteen"), "12, 13");
    }

    #[test]
    fn en_hundreds_thousands() {
        assert_eq!(en("one hundred and five"), "105");
        assert_eq!(en("two thousand twenty-six"), "2026");
        assert_eq!(en("forty thousand"), "40,000");
        assert_eq!(
            en("one hundred and twenty-three thousand four hundred and fifty-six"),
            "123,456"
        );
        assert_eq!(en("three million"), "3,000,000");
    }

    #[test]
    fn en_units_percent() {
        assert_eq!(en("twenty-one percent"), "21%");
        assert_eq!(en("five per cent"), "5%");
        assert_eq!(en("50 percent"), "50%");
        assert_eq!(en("three hours"), "3 hours");
        assert_eq!(en("one hours"), "1 hours");
        assert_eq!(en("seven %"), "7 %");
    }

    #[test]
    fn en_decimals() {
        assert_eq!(en("two point five"), "2.5");
        assert_eq!(en("zero point zero five"), "0.05");
        assert_eq!(en("three point five percent"), "3.5%");
    }

    #[test]
    fn en_punctuation_and_case() {
        assert_eq!(en("Twenty people."), "20 people.");
        assert_eq!(
            en("We sold Fifty items, then two."),
            "We sold 50 items, then two."
        );
        assert_eq!(en("the first and second"), "the first and second");
    }

    #[test]
    fn other_languages_and_digits_unchanged() {
        assert_eq!(conv("vingt personnes", "de"), "vingt personnes");
        assert_eq!(conv("twenty", "es"), "twenty");
        assert_eq!(en("2 and 30 items"), "2 and 30 items");
        assert_eq!(conv("vingt", "fr-FR"), "20");
        assert_eq!(conv("", "fr"), "");
    }
}
