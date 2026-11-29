//! B51 N3a, against real models: a tokenizer built from a GGUF file's
//! metadata must give the same ids as the model's own `tokenizer.json`.
//! No model is downloaded by the test suite, so this runs only when
//! `CORVID_GGUF_REFERENCE` names pairs `<file.gguf>|<tokenizer.json>`,
//! separated by `;`. The GGUF file may be cut after its metadata.
#![cfg(feature = "gguf")]

use corvid_models::GgufFile;

const TEXTS: [&str; 12] = [
    "Hello, world! It's a test; we'll see if they're right.",
    "Numbers: 1, 12, 123, 1234, 12345 and 3.14159, -42, 1e10.",
    "naïve café, Ünïcödé, straße, Ελληνικά, русский, 日本語のテキスト, 中文分词, 한국어.",
    "emoji 🙂👍🏽🇺🇬 and symbols ©®™ ∑∫√ ≠ ≤ ≥",
    "    indented\n\tcode {\n        return x + 1;\n    }\n\n\n",
    "fn main() { println!(\"{}\", a.b().c[0]); } // comment",
    "SHOUTING DON'T WON'T I'M YOU'LL WE'VE HE'D",
    "trailing spaces   \n  leading spaces and\r\nwindows newlines\r\n",
    "<|im_start|>user\nHi there<|im_end|>\n<|im_start|>assistant\n",
    "a  b   c    d     e",
    "https://example.com/path?query=1&x=y#frag user@example.org",
    "",
];

#[test]
#[ignore = "needs CORVID_GGUF_REFERENCE; see the module comment"]
fn a_gguf_tokenizer_matches_the_models_own_tokenizer() {
    let pairs = std::env::var("CORVID_GGUF_REFERENCE").expect("CORVID_GGUF_REFERENCE names the files");
    for pair in pairs.split(';').filter(|pair| !pair.is_empty()) {
        let (gguf, json) = pair.split_once('|').expect("each pair is <file.gguf>|<tokenizer.json>");
        let model = GgufFile::open(std::path::Path::new(gguf), gguf).unwrap_or_else(|e| panic!("{gguf}: {e}"));
        let reference = tokenizers::Tokenizer::from_file(json).unwrap_or_else(|e| panic!("{json}: {e}"));
        for text in TEXTS {
            let ours = model.encode(text).unwrap();
            let theirs = reference.encode(text, true).unwrap().get_ids().to_vec();
            assert_eq!(ours, theirs, "{gguf}: the ids of {text:?} differ");
            assert_eq!(
                model.decode(&ours).unwrap(),
                reference.decode(&theirs, true).unwrap(),
                "{gguf}: the decoded text of {text:?} differs"
            );
        }
        eprintln!("{gguf}: {} texts match", TEXTS.len());
    }
}
