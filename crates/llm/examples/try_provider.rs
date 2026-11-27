//! Development check against a running endpoint:
//! `cargo run -p cv-llm --example try_provider -- <base-url> <model>`
#![allow(clippy::print_stdout, clippy::unwrap_used, clippy::expect_used)]
use std::sync::atomic::AtomicBool;

fn main() {
    let mut a = std::env::args().skip(1);
    let (base, model) = (a.next().expect("base url"), a.next().expect("model"));
    let p = cv_llm::OpenAiCompatible::new(&base, &model, Some("test-key".into()));
    let lang = cv_domain::SummaryLanguage::Code("fr".into());
    let segs = vec!["Moi: On lance la bêta vendredi.".to_owned()];
    let job = cv_llm::SummaryJob {
        body: "Custom prompt body.",
        transcript_segments: &segs,
        notes: "",
        lang: &lang,
        budget_chars: 24_000,
    };
    let mut streamed = String::new();
    let r = cv_llm::summarize_long(
        &p,
        &job,
        &mut |c| streamed.push_str(c),
        &AtomicBool::new(false),
    );
    println!("result: {r:?}\nstreamed: {streamed:?}");
}
