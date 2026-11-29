//! Post-processing of the raw transcript (pure functions).
//!
//! Order: voice commands -> light clean-up -> vocabulary -> normalisation.
//! Voice commands only run for English; the light clean-up runs for English and French.

const NBSP: char = '\u{00A0}';
const NNBSP: char = '\u{202F}';

#[derive(Clone, Debug)]
pub struct PostOptions<'a> {
    /// Detected (or first dictation) language, e.g. "fr" or "en".
    pub language: Option<String>,
    pub light_cleanup: bool,
    pub voice_commands: bool,
    /// (phrase, replacement) pairs.
    pub vocabulary: &'a [(String, String)],
    /// Apply French spacing rules when the language is French.
    pub french_typography: bool,
}

impl Default for PostOptions<'_> {
    fn default() -> Self {
        Self {
            language: None,
            light_cleanup: false,
            voice_commands: false,
            vocabulary: &[],
            french_typography: true,
        }
    }
}

impl PostOptions<'_> {
    fn is_lang(&self, code: &str) -> bool {
        self.language.as_deref().is_some_and(|l| {
            l.split(['-', '_'])
                .next()
                .is_some_and(|p| p.eq_ignore_ascii_case(code))
        })
    }
}

/// Runs the whole pipeline on `raw`.
#[must_use]
pub fn postprocess(raw: &str, opts: &PostOptions<'_>) -> String {
    let mut toks = tokenize(raw);
    let english = opts.is_lang("en");
    if english && opts.voice_commands {
        toks = voice_commands(toks);
    }
    if opts.light_cleanup {
        if english {
            toks = light_cleanup(toks, FILLERS, KEEP_DOUBLED_EN);
        } else if opts.is_lang("fr") {
            toks = light_cleanup(toks, FILLERS_FR, KEEP_DOUBLED_FR);
        }
    }
    if !opts.vocabulary.is_empty() {
        toks = apply_vocabulary(toks, opts.vocabulary);
    }
    normalise(toks, opts.is_lang("fr") && opts.french_typography)
}

/// Appends one space when enabled and the text does not already end with whitespace.
#[must_use]
pub fn with_trailing_space(text: &str, enabled: bool) -> String {
    let mut out = text.to_owned();
    if enabled && !out.is_empty() && !out.ends_with(char::is_whitespace) {
        out.push(' ');
    }
    out
}

// ---------------------------------------------------------------- tokens

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Word,
    Punct,
    Newline,
}

#[derive(Clone, Debug)]
struct Tok {
    text: String,
    kind: Kind,
    /// Space written before this token (`None` = glued to the previous one).
    space: Option<char>,
    /// Created by a voice command.
    inserted: bool,
}

impl Tok {
    fn new(text: impl Into<String>, kind: Kind, space: Option<char>) -> Self {
        Self {
            text: text.into(),
            kind,
            space,
            inserted: false,
        }
    }

    fn punct_char(&self) -> Option<char> {
        if self.kind == Kind::Punct {
            self.text.chars().next()
        } else {
            None
        }
    }

    fn is_punct_in(&self, set: &str) -> bool {
        self.punct_char().is_some_and(|c| set.contains(c))
    }

    fn is_word(&self) -> bool {
        self.kind == Kind::Word
    }

    fn lower(&self) -> String {
        self.text.to_lowercase()
    }
}

fn tokenize(s: &str) -> Vec<Tok> {
    let chars: Vec<char> = s.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    let mut pending_space = false;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            let mut newlines = 0;
            while i < chars.len() && chars[i].is_whitespace() {
                if chars[i] == '\n' {
                    newlines += 1;
                }
                i += 1;
            }
            if newlines > 0 {
                toks.push(Tok::new("\n".repeat(newlines), Kind::Newline, None));
                pending_space = false;
            } else {
                pending_space = true;
            }
            continue;
        }
        let space = if pending_space { Some(' ') } else { None };
        pending_space = false;
        if c.is_alphanumeric() {
            let start = i;
            while i < chars.len() {
                let ch = chars[i];
                let inner = matches!(ch, '\'' | '\u{2019}' | '-')
                    && i > start
                    && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric());
                if ch.is_alphanumeric() || inner {
                    i += 1;
                } else {
                    break;
                }
            }
            toks.push(Tok::new(
                chars[start..i].iter().collect::<String>(),
                Kind::Word,
                space,
            ));
        } else {
            toks.push(Tok::new(c.to_string(), Kind::Punct, space));
            i += 1;
        }
    }
    toks
}

fn capitalise(s: &str) -> String {
    let mut it = s.chars();
    match it.next() {
        Some(f) => f.to_uppercase().chain(it).collect(),
        None => String::new(),
    }
}

// -------------------------------------------------------- voice commands

#[derive(Clone, Copy)]
enum Cmd {
    Punct(char),
    Newline(usize),
    Open,
    Close,
    Scratch,
    At,
    Hash,
    Percent,
    Tld(&'static str),
}

const COMMANDS: &[(&[&str], Cmd)] = &[
    (&["comma"], Cmd::Punct(',')),
    (&["period"], Cmd::Punct('.')),
    (&["full", "stop"], Cmd::Punct('.')),
    (&["question", "mark"], Cmd::Punct('?')),
    (&["exclamation", "mark"], Cmd::Punct('!')),
    (&["exclamation", "point"], Cmd::Punct('!')),
    (&["colon"], Cmd::Punct(':')),
    (&["new", "line"], Cmd::Newline(1)),
    (&["new", "paragraph"], Cmd::Newline(2)),
    (&["open", "parenthesis"], Cmd::Open),
    (&["close", "parenthesis"], Cmd::Close),
    (&["scratch", "that"], Cmd::Scratch),
    (&["at", "sign"], Cmd::At),
    (&["hashtag"], Cmd::Hash),
    (&["percent"], Cmd::Percent),
    (&["dot", "com"], Cmd::Tld("com")),
    (&["dot", "org"], Cmd::Tld("org")),
    (&["dot", "net"], Cmd::Tld("net")),
    (&["dot", "fr"], Cmd::Tld("fr")),
];

const PUNCT_RUN: &str = ",.;:!?";

fn match_command(toks: &[Tok], i: usize) -> Option<(Cmd, usize)> {
    COMMANDS.iter().find_map(|(words, cmd)| {
        let ok = words.iter().enumerate().all(|(k, w)| {
            toks.get(i + k)
                .is_some_and(|t| t.is_word() && t.lower() == *w)
        });
        ok.then_some((*cmd, words.len()))
    })
}

struct Builder {
    out: Vec<Tok>,
    glue_next: bool,
}

impl Builder {
    fn push(&mut self, mut t: Tok) {
        if std::mem::take(&mut self.glue_next) {
            t.space = None;
        }
        self.out.push(t);
    }

    fn push_inserted(&mut self, text: &str, kind: Kind, space: Option<char>) {
        let mut t = Tok::new(text, kind, space);
        t.inserted = true;
        self.push(t);
    }
}

fn skip_punct_run(toks: &[Tok], i: &mut usize) {
    while toks.get(*i).is_some_and(|t| t.is_punct_in(PUNCT_RUN)) {
        *i += 1;
    }
}

fn voice_commands(toks: Vec<Tok>) -> Vec<Tok> {
    let mut b = Builder {
        out: Vec::new(),
        glue_next: false,
    };
    let mut i = 0;
    while i < toks.len() {
        let Some((cmd, len)) = match_command(&toks, i) else {
            b.push(toks[i].clone());
            i += 1;
            continue;
        };
        let first_space = toks[i].space;
        i += len;
        match cmd {
            Cmd::Punct(p) => {
                // "store, period" -> "store."
                if b.out
                    .last()
                    .is_some_and(|t| !t.inserted && t.is_punct_in(PUNCT_RUN))
                {
                    b.out.pop();
                }
                b.push_inserted(&p.to_string(), Kind::Punct, None);
                skip_punct_run(&toks, &mut i);
            }
            Cmd::Newline(n) => {
                b.push_inserted(&"\n".repeat(n), Kind::Newline, None);
                b.glue_next = true;
                skip_punct_run(&toks, &mut i);
            }
            Cmd::Open => {
                b.push_inserted("(", Kind::Punct, first_space);
                b.glue_next = true;
            }
            Cmd::Close => b.push_inserted(")", Kind::Punct, None),
            Cmd::At => {
                b.push_inserted("@", Kind::Punct, None);
                b.glue_next = true;
            }
            Cmd::Hash => {
                b.push_inserted("#", Kind::Punct, first_space);
                b.glue_next = true;
            }
            Cmd::Percent => b.push_inserted("%", Kind::Punct, None),
            Cmd::Tld(tld) => {
                b.push(Tok::new(".", Kind::Punct, None));
                b.push(Tok::new(tld, Kind::Word, None));
            }
            Cmd::Scratch => {
                scratch(&mut b.out);
                skip_punct_run(&toks, &mut i);
            }
        }
    }
    let mut out = b.out;
    capitalise_after_commands(&mut out);
    out
}

/// Deletes the preceding sentence/clause (back to the previous sentence end or line break).
fn scratch(out: &mut Vec<Tok>) {
    while out.last().is_some_and(|t| t.is_punct_in(PUNCT_RUN)) {
        out.pop();
    }
    while out
        .last()
        .is_some_and(|t| t.kind != Kind::Newline && !t.is_punct_in(".?!"))
    {
        out.pop();
    }
}

fn capitalise_after_commands(toks: &mut [Tok]) {
    for i in 1..toks.len() {
        let prev = &toks[i - 1];
        let trigger = prev.inserted
            && match prev.kind {
                Kind::Newline => true,
                Kind::Punct => prev.is_punct_in(".?!") && toks[i].space.is_some(),
                Kind::Word => false,
            };
        if trigger && toks[i].is_word() {
            toks[i].text = capitalise(&toks[i].text);
        }
    }
}

// -------------------------------------------------------- light clean-up

const FILLERS: &[&str] = &["um", "umm", "uh", "uhh", "uhm", "erm", "hmm", "hmmm"];
/// French hesitations (only sounds that are never real words).
const FILLERS_FR: &[&str] = &[
    "euh", "euhh", "euuh", "euhm", "heu", "heuu", "hum", "humm", "hmm", "hmmm", "mmh", "mmm",
];
/// Words that are often said twice on purpose ("very very", numbers like "twenty twenty").
const KEEP_DOUBLED_EN: &[&str] = &[
    "very", "really", "no", "yes", "bye", "so", "one", "two", "three", "four", "five", "six",
    "seven", "eight", "nine", "ten", "eleven", "twelve", "twenty", "thirty", "forty", "fifty",
    "sixty", "seventy", "eighty", "ninety", "hundred", "thousand",
];
/// French words that are repeated on purpose: reflexive verbs ("nous nous sommes vus"),
/// emphasis ("très très", "si si") and numbers ("vingt vingt", "deux deux").
const KEEP_DOUBLED_FR: &[&str] = &[
    "nous",
    "vous",
    "très",
    "trop",
    "si",
    "non",
    "oui",
    "bien",
    "vite",
    "encore",
    "beaucoup",
    "tout",
    "plus",
    "ah",
    "oh",
    "ha",
    "un",
    "une",
    "deux",
    "trois",
    "quatre",
    "cinq",
    "six",
    "sept",
    "huit",
    "neuf",
    "dix",
    "onze",
    "douze",
    "treize",
    "quatorze",
    "quinze",
    "seize",
    "vingt",
    "trente",
    "quarante",
    "cinquante",
    "soixante",
    "cent",
    "mille",
    "bye",
    "allez",
];

fn light_cleanup(toks: Vec<Tok>, fillers: &[&str], keep_doubled: &[&str]) -> Vec<Tok> {
    let mut out: Vec<Tok> = Vec::with_capacity(toks.len());
    let mut cap_next = false;
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if t.is_word() && fillers.contains(&t.lower().as_str()) {
            let boundary = out
                .last()
                .is_none_or(|p| p.kind == Kind::Newline || p.is_punct_in(".?!"));
            let clause_start = out.last().is_none_or(|p| p.kind != Kind::Word);
            i += 1;
            if clause_start && toks.get(i).is_some_and(|n| n.is_punct_in(",")) {
                i += 1;
            }
            if boundary {
                cap_next = true;
            }
            continue;
        }
        let mut t = t.clone();
        if cap_next && t.is_word() {
            t.text = capitalise(&t.text);
        }
        cap_next = false;
        // Immediate stutter: "I I think" -> "I think".
        let stutter = t.is_word()
            && t.text.chars().any(char::is_alphabetic)
            && !keep_doubled.contains(&t.lower().as_str())
            && out
                .last()
                .is_some_and(|p| p.is_word() && p.lower() == t.lower());
        if !stutter {
            out.push(t);
        }
        i += 1;
    }
    out
}

// ------------------------------------------------------------ vocabulary

struct Entry {
    key: Vec<(Kind, String)>,
    replacement: String,
    chars: usize,
}

/// Splits French-style elisions ("l'Cravoïs" -> "l'" + "Cravoïs") so the word can match.
fn split_elisions(toks: Vec<Tok>) -> Vec<Tok> {
    let mut out = Vec::with_capacity(toks.len());
    for t in toks {
        let split = if t.is_word() {
            t.text
                .char_indices()
                .find(|(_, c)| matches!(c, '\'' | '\u{2019}'))
                .map(|(idx, c)| idx + c.len_utf8())
                .filter(|&end| end < t.text.len() && t.text[..end].chars().count() <= 6)
        } else {
            None
        };
        match split {
            Some(end) => {
                out.push(Tok::new(&t.text[..end], Kind::Word, t.space));
                out.push(Tok::new(&t.text[end..], Kind::Word, None));
            }
            None => out.push(t),
        }
    }
    out
}

fn apply_vocabulary(toks: Vec<Tok>, vocab: &[(String, String)]) -> Vec<Tok> {
    let mut entries: Vec<Entry> = vocab
        .iter()
        .filter_map(|(phrase, replacement)| {
            let key: Vec<(Kind, String)> = tokenize(phrase.trim())
                .into_iter()
                .filter(|t| t.kind != Kind::Newline)
                .map(|t| (t.kind, t.lower()))
                .collect();
            (!key.is_empty()).then(|| Entry {
                key,
                replacement: replacement.trim().to_owned(),
                chars: phrase.chars().count(),
            })
        })
        .collect();
    entries.sort_by(|a, b| b.key.len().cmp(&a.key.len()).then(b.chars.cmp(&a.chars)));

    let toks = split_elisions(toks);
    let lowered: Vec<String> = toks.iter().map(Tok::lower).collect();
    let mut out = Vec::with_capacity(toks.len());
    let mut i = 0;
    while i < toks.len() {
        let hit = entries.iter().find(|e| {
            e.key.iter().enumerate().all(|(k, (kind, text))| {
                toks.get(i + k)
                    .is_some_and(|t| t.kind == *kind && lowered[i + k] == *text)
            })
        });
        match hit {
            Some(e) => {
                if !e.replacement.is_empty() {
                    out.push(Tok::new(e.replacement.clone(), Kind::Word, toks[i].space));
                }
                i += e.key.len();
            }
            None => {
                out.push(toks[i].clone());
                i += 1;
            }
        }
    }
    out
}

// ---------------------------------------------------------- normalisation

const NO_SPACE_BEFORE: &str = ",.?!;:)\u{2026}";

fn normalise(mut toks: Vec<Tok>, french: bool) -> String {
    while toks.first().is_some_and(|t| t.kind == Kind::Newline) {
        toks.remove(0);
    }
    for i in 0..toks.len() {
        if toks[i].kind == Kind::Newline {
            continue;
        }
        let prev_is_break = i == 0 || toks[i - 1].kind == Kind::Newline;
        let attached_next = toks
            .get(i + 1)
            .is_some_and(|n| n.is_word() && n.space.is_none());
        let glued = prev_is_break
            || toks[i - 1].is_punct_in("(")
            || (toks[i].is_punct_in(NO_SPACE_BEFORE) && !attached_next);
        if glued {
            toks[i].space = None;
        } else if toks[i].space.is_some() {
            toks[i].space = Some(' ');
        }
    }
    if french {
        french_typography(&mut toks);
    }
    let mut s = String::new();
    for (i, t) in toks.iter().enumerate() {
        if let (true, Some(c)) = (i > 0 && t.kind != Kind::Newline, t.space) {
            s.push(c);
        }
        s.push_str(&t.text);
    }
    s
}

fn french_typography(toks: &mut [Tok]) {
    for i in 1..toks.len() {
        let after_content = toks[i - 1].is_word() || toks[i - 1].is_punct_in(")\u{00BB}");
        let boundary_after = toks.get(i + 1).is_none_or(|n| {
            n.space.is_some() || n.kind == Kind::Newline || n.is_punct_in(")\u{00BB}\"?!")
        });
        if toks[i].is_punct_in(";?!") && after_content && boundary_after {
            toks[i].space = Some(NNBSP);
        } else if toks[i].is_punct_in(":") && after_content && boundary_after {
            toks[i].space = Some(NBSP);
        } else if toks[i].is_punct_in("\u{00BB}") && toks[i - 1].kind != Kind::Newline {
            if !toks[i - 1].is_punct_in("\u{00AB}") {
                toks[i].space = Some(NBSP);
            }
        } else if toks[i - 1].is_punct_in("\u{00AB}") && toks[i].kind != Kind::Newline {
            toks[i].space = Some(NBSP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> PostOptions<'static> {
        PostOptions {
            language: Some("en".to_owned()),
            light_cleanup: true,
            voice_commands: true,
            ..PostOptions::default()
        }
    }

    fn fr() -> PostOptions<'static> {
        PostOptions {
            language: Some("fr".to_owned()),
            light_cleanup: true,
            voice_commands: true,
            ..PostOptions::default()
        }
    }

    fn run(s: &str) -> String {
        postprocess(s, &en())
    }

    fn vocab(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect()
    }

    // ---- voice commands

    #[test]
    fn punctuation_commands() {
        assert_eq!(run("hello comma world period"), "hello, world.");
        assert_eq!(run("really question mark"), "really?");
        assert_eq!(run("wow exclamation mark"), "wow!");
        assert_eq!(run("wow exclamation point"), "wow!");
        assert_eq!(run("note colon buy milk"), "note: buy milk");
        assert_eq!(run("the end full stop"), "the end.");
    }

    #[test]
    fn commands_are_case_insensitive_and_whole_word() {
        assert_eq!(run("Hello Comma world"), "Hello, world");
        assert_eq!(run("commas are fine"), "commas are fine");
        assert_eq!(run("periodic table"), "periodic table");
    }

    #[test]
    fn model_punctuation_around_commands_is_absorbed() {
        assert_eq!(run("Hello comma, world period."), "Hello, world.");
        assert_eq!(
            run("I went to the store, period. Then home."),
            "I went to the store. Then home."
        );
        assert_eq!(run("Really question mark?"), "Really?");
    }

    #[test]
    fn capitalises_after_sentence_end_and_newline() {
        assert_eq!(run("hello period world"), "hello. World");
        assert_eq!(
            run("hello question mark are you there"),
            "hello? Are you there"
        );
        assert_eq!(run("one new line two"), "one\nTwo");
        assert_eq!(run("one new paragraph two"), "one\n\nTwo");
    }

    #[test]
    fn does_not_capitalise_existing_text_or_after_comma() {
        assert_eq!(run("e.g. this works"), "e.g. this works");
        assert_eq!(run("hello comma world"), "hello, world");
    }

    #[test]
    fn parentheses() {
        assert_eq!(
            run("call me open parenthesis later close parenthesis ok"),
            "call me (later) ok"
        );
    }

    #[test]
    fn symbols() {
        assert_eq!(
            run("mail john at sign example dot com now"),
            "mail john@example.com now"
        );
        assert_eq!(run("site example dot org"), "site example.org");
        assert_eq!(
            run("site example dot net slash x"),
            "site example.net slash x"
        );
        assert_eq!(run("lemonde dot fr"), "lemonde.fr");
        assert_eq!(run("use hashtag winning today"), "use #winning today");
        assert_eq!(run("up 50 percent today"), "up 50% today");
    }

    #[test]
    fn dot_com_is_not_capitalised_after_it() {
        assert_eq!(
            run("go to example dot com period then stop"),
            "go to example.com. Then stop"
        );
    }

    #[test]
    fn scratch_that_deletes_current_sentence() {
        assert_eq!(run("one two scratch that three"), "three");
        assert_eq!(
            run("First one. Second one scratch that third one"),
            "First one. third one"
        );
        assert_eq!(
            run("First one. Second one. scratch that Third."),
            "First one. Third."
        );
        assert_eq!(run("A period b scratch that c"), "A. C");
        assert_eq!(run("scratch that hello"), "hello");
    }

    #[test]
    fn scratch_stops_at_newline() {
        assert_eq!(
            run("line one new line line two scratch that done"),
            "line one\nDone"
        );
    }

    #[test]
    fn commands_disabled_or_not_english_are_left_alone() {
        let mut o = en();
        o.voice_commands = false;
        assert_eq!(postprocess("hello comma world", &o), "hello comma world");
        assert_eq!(postprocess("hello comma world", &fr()), "hello comma world");
        let none = PostOptions {
            voice_commands: true,
            ..PostOptions::default()
        };
        assert_eq!(postprocess("hello comma world", &none), "hello comma world");
    }

    #[test]
    fn language_tag_with_region() {
        let o = PostOptions {
            language: Some("en-US".to_owned()),
            voice_commands: true,
            ..PostOptions::default()
        };
        assert_eq!(postprocess("a comma b", &o), "a, b");
    }

    // ---- light clean-up

    #[test]
    fn removes_fillers() {
        assert_eq!(run("so um I think uh it works"), "so I think it works");
        assert_eq!(run("Erm, hello there"), "Hello there");
        assert_eq!(run("well, um, maybe"), "well, maybe");
        assert_eq!(run("well um, maybe"), "well, maybe");
        assert_eq!(run("Hello. Um, the plan"), "Hello. The plan");
        assert_eq!(run("hmm that is it"), "That is it");
        assert_eq!(run("yes um."), "yes.");
    }

    #[test]
    fn fillers_only_match_whole_words() {
        assert_eq!(run("umbrella and humming"), "umbrella and humming");
    }

    #[test]
    fn removes_stutters() {
        assert_eq!(run("I I think so"), "I think so");
        assert_eq!(run("the The cat"), "the cat");
        assert_eq!(run("we we we agree"), "we agree");
        assert_eq!(run("I um I think"), "I think");
    }

    #[test]
    fn stutters_not_removed_across_punctuation_or_numbers() {
        assert_eq!(run("no, no way"), "no, no way");
        assert_eq!(run("stop. Stop it"), "stop. Stop it");
        assert_eq!(run("call 11 11"), "call 11 11");
        assert_eq!(run("one\none"), "one\none");
    }

    #[test]
    fn cleanup_disabled() {
        let mut o = en();
        o.light_cleanup = false;
        assert_eq!(postprocess("um I I think", &o), "um I I think");
    }

    #[test]
    fn french_is_untouched_by_english_commands() {
        let s = "il y a un um problème comma period";
        assert_eq!(postprocess(s, &fr()), s);
        assert_eq!(postprocess("bon, bon", &fr()), "bon, bon");
    }

    fn run_fr(s: &str) -> String {
        postprocess(s, &fr())
    }

    #[test]
    fn french_hesitations_are_removed() {
        assert_eq!(
            run_fr("alors euh je pense que heu ça marche"),
            "alors je pense que ça marche"
        );
        assert_eq!(run_fr("Euh, bonjour à tous"), "Bonjour à tous");
        assert_eq!(run_fr("bon, euh, on y va"), "bon, on y va");
        assert_eq!(run_fr("C'est fini. Hum, la suite"), "C'est fini. La suite");
        assert_eq!(run_fr("d'accord euh."), "d'accord.");
        // Real words that only look like hesitations are left alone.
        assert_eq!(run_fr("un heureux humoriste"), "un heureux humoriste");
    }

    #[test]
    fn french_words_said_twice_by_mistake_are_removed() {
        assert_eq!(run_fr("le le projet avance"), "le projet avance");
        assert_eq!(run_fr("je je pense que que oui"), "je pense que oui");
        assert_eq!(run_fr("il euh il viendra"), "il viendra");
    }

    #[test]
    fn french_words_repeated_on_purpose_stay() {
        assert_eq!(run_fr("nous nous sommes vus"), "nous nous sommes vus");
        assert_eq!(run_fr("vous vous trompez"), "vous vous trompez");
        assert_eq!(run_fr("c'est très très bien"), "c'est très très bien");
        assert_eq!(run_fr("si si, je t'assure"), "si si, je t'assure");
        assert_eq!(run_fr("en vingt vingt"), "en vingt vingt");
        assert_eq!(run_fr("non, non merci"), "non, non merci");
    }

    #[test]
    fn english_numbers_and_emphasis_said_twice_stay() {
        assert_eq!(run("back in twenty twenty"), "back in twenty twenty");
        assert_eq!(run("it is very very good"), "it is very very good");
    }

    #[test]
    fn french_cleanup_can_be_turned_off_and_other_languages_are_left_alone() {
        let mut o = fr();
        o.light_cleanup = false;
        assert_eq!(postprocess("euh le le chat", &o), "euh le le chat");
        let mut de = fr();
        de.language = Some("de".into());
        assert_eq!(postprocess("äh das das ist", &de), "äh das das ist");
    }

    // ---- vocabulary

    #[test]
    fn vocabulary_basic_case_insensitive() {
        let v = vocab(&[("Cravoïs", "VoiceCraft")]);
        let o = PostOptions {
            language: Some("fr".to_owned()),
            vocabulary: &v,
            ..PostOptions::default()
        };
        assert_eq!(
            postprocess("Utilise cravoïs et CRAVOÏS.", &o),
            "Utilise VoiceCraft et VoiceCraft."
        );
    }

    #[test]
    fn vocabulary_whole_word_only() {
        let v = vocab(&[("cat", "dog")]);
        let o = PostOptions {
            vocabulary: &v,
            ..PostOptions::default()
        };
        assert_eq!(
            postprocess("cat concat cats cat's cat.", &o),
            "dog concat cats cat's dog."
        );
    }

    #[test]
    fn vocabulary_multi_word_and_longest_first() {
        let v = vocab(&[("open", "OPEN"), ("open a i", "OpenAI"), ("a i", "AI")]);
        let o = PostOptions {
            vocabulary: &v,
            ..PostOptions::default()
        };
        assert_eq!(
            postprocess("we use Open A I and a i", &o),
            "we use OpenAI and AI"
        );
        assert_eq!(postprocess("open the door", &o), "OPEN the door");
    }

    #[test]
    fn vocabulary_keeps_replacement_casing_at_sentence_start() {
        let v = vocab(&[("i phone", "iPhone"), ("nodejs", "node.js")]);
        let o = PostOptions {
            vocabulary: &v,
            ..PostOptions::default()
        };
        assert_eq!(
            postprocess("I phone is nice. Nodejs too", &o),
            "iPhone is nice. node.js too"
        );
    }

    #[test]
    fn vocabulary_with_elision_and_unicode() {
        let v = vocab(&[("Cravoïs", "VoiceCraft"), ("élan", "Élan")]);
        let o = PostOptions {
            language: Some("fr".to_owned()),
            vocabulary: &v,
            ..PostOptions::default()
        };
        assert_eq!(
            postprocess("l'cravoïs et d’Cravoïs", &o),
            "l'VoiceCraft et d’VoiceCraft"
        );
        assert_eq!(postprocess("Élan élanc", &o), "Élan élanc");
        assert_eq!(postprocess("don't stop", &o), "don't stop");
    }

    #[test]
    fn vocabulary_punctuated_phrase_and_empty_cases() {
        let v = vocab(&[("c plus plus", "C++"), ("", "x"), ("  ", "y"), ("gone", "")]);
        let o = PostOptions {
            vocabulary: &v,
            ..PostOptions::default()
        };
        assert_eq!(postprocess("I like c plus plus", &o), "I like C++");
        assert_eq!(postprocess("it is gone now", &o), "it is now");
    }

    #[test]
    fn vocabulary_runs_after_cleanup_and_commands() {
        let v = vocab(&[("kraft voice", "VoiceCraft")]);
        let mut o = en();
        o.vocabulary = &v;
        assert_eq!(
            postprocess("um kraft kraft voice comma nice", &o),
            "VoiceCraft, nice"
        );
    }

    // ---- normalisation

    #[test]
    fn collapses_spaces_and_trims() {
        let o = PostOptions::default();
        assert_eq!(postprocess("  hello    world  ", &o), "hello world");
        assert_eq!(postprocess("", &o), "");
        assert_eq!(postprocess("   ", &o), "");
    }

    #[test]
    fn fixes_space_around_punctuation() {
        let o = PostOptions::default();
        assert_eq!(
            postprocess("hello , world . ok ? yes !", &o),
            "hello, world. ok? yes!"
        );
        assert_eq!(postprocess("see ( this ) now", &o), "see (this) now");
        assert_eq!(postprocess("a ; b : c", &o), "a; b: c");
    }

    #[test]
    fn leaves_numbers_urls_and_dotfiles_alone() {
        let o = PostOptions::default();
        assert_eq!(
            postprocess("pi is 3.14 at 12:30", &o),
            "pi is 3.14 at 12:30"
        );
        assert_eq!(
            postprocess("see example.com/x?y=1", &o),
            "see example.com/x?y=1"
        );
        assert_eq!(
            postprocess("edit .gitignore now", &o),
            "edit .gitignore now"
        );
    }

    #[test]
    fn newlines_are_preserved() {
        let o = PostOptions::default();
        assert_eq!(postprocess("a  \n\n  b", &o), "a\n\nb");
        assert_eq!(postprocess("\n\nhello", &o), "hello");
        assert_eq!(run("hello new paragraph"), "hello\n\n");
    }

    #[test]
    fn french_typography_spaces() {
        let o = fr();
        assert_eq!(
            postprocess("Bonjour ! Comment ça va ? Bien ; merci : super", &o),
            "Bonjour\u{202F}! Comment ça va\u{202F}? Bien\u{202F}; merci\u{00A0}: super"
        );
        assert_eq!(postprocess("Bonjour!", &o), "Bonjour\u{202F}!");
        assert_eq!(postprocess("Il dit:oui", &o), "Il dit:oui");
        assert_eq!(postprocess("Il dit:", &o), "Il dit\u{00A0}:");
    }

    #[test]
    fn french_typography_leaves_numbers_and_urls() {
        let o = fr();
        assert_eq!(
            postprocess("à 12:30 sur https://a.fr/x?y=1", &o),
            "à 12:30 sur https://a.fr/x?y=1"
        );
        assert_eq!(postprocess("Vraiment ?!", &o), "Vraiment\u{202F}?!");
    }

    #[test]
    fn french_guillemets() {
        let o = fr();
        assert_eq!(
            postprocess("Il a dit «bonjour» hier", &o),
            "Il a dit «\u{00A0}bonjour\u{00A0}» hier"
        );
        assert_eq!(
            postprocess("Il a dit « bonjour » hier", &o),
            "Il a dit «\u{00A0}bonjour\u{00A0}» hier"
        );
    }

    #[test]
    fn french_typography_can_be_disabled_and_is_french_only() {
        let mut o = fr();
        o.french_typography = false;
        assert_eq!(postprocess("Bonjour !", &o), "Bonjour!");
        assert_eq!(postprocess("Hello !", &en()), "Hello!");
    }

    #[test]
    fn trailing_space() {
        assert_eq!(with_trailing_space("hello", true), "hello ");
        assert_eq!(with_trailing_space("hello", false), "hello");
        assert_eq!(with_trailing_space("hello ", true), "hello ");
        assert_eq!(with_trailing_space("hello\n", true), "hello\n");
        assert_eq!(with_trailing_space("", true), "");
    }
}
