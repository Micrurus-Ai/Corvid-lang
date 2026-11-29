//! A GGUF file's tokenizer, built from its `tokenizer.ggml.*` metadata with
//! Hugging Face `tokenizers`. Only byte-level BPE files whose pre-tokenizer
//! is known exactly are taken: a wrong split gives fluent nonsense with no
//! error, so an unknown one is refused by name, never guessed.

use super::metadata::Metadata;
use tokenizers::decoders::byte_level::ByteLevel as ByteLevelDecoder;
use tokenizers::models::bpe::BPE;
use tokenizers::normalizers::unicode::NFC;
use tokenizers::pre_tokenizers::byte_level::ByteLevel;
use tokenizers::pre_tokenizers::sequence::Sequence;
use tokenizers::pre_tokenizers::split::{Split, SplitPattern};
use tokenizers::{AddedToken, SplitDelimiterBehavior, Tokenizer};

/// How a pre-tokenizer splits text before BPE, by `tokenizer.ggml.pre`.
/// Each is the split the model's own `tokenizer.json` declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreTokenizer {
    /// Qwen2, Qwen2.5 and Qwen3: one digit at a time, NFC first.
    Qwen2,
    /// Llama 3: up to three digits together, whole words looked up first.
    Llama3,
}

impl PreTokenizer {
    const ALL: [PreTokenizer; 2] = [PreTokenizer::Qwen2, PreTokenizer::Llama3];

    fn name(self) -> &'static str {
        match self {
            PreTokenizer::Qwen2 => "qwen2",
            PreTokenizer::Llama3 => "llama-bpe",
        }
    }

    fn pattern(self) -> &'static str {
        match self {
            PreTokenizer::Qwen2 => {
                r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+"
            }
            PreTokenizer::Llama3 => {
                r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}{1,3}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+"
            }
        }
    }
}

/// `token_type` values GGUF writes.
const CONTROL: u64 = 3;
const USER_DEFINED: u64 = 4;

#[derive(Debug)]
pub(super) struct Vocab {
    tokenizer: Tokenizer,
    tokens: Vec<String>,
    /// The beginning-of-sequence token, when the file asks for it to start
    /// every input.
    bos: Option<u32>,
    /// The tokens the file names as its beginning and end of a sequence,
    /// which a chat template writes as `bos_token` and `eos_token`.
    named: NamedTokens,
}

#[derive(Debug, Clone, Copy, Default)]
struct NamedTokens {
    bos: Option<u32>,
    eos: Option<u32>,
}

impl NamedTokens {
    fn read(metadata: &Metadata<'_>, count: usize) -> Result<Self, String> {
        let id = |key: &str| -> Result<Option<u32>, String> {
            match metadata.optional_count(key)? {
                None => Ok(None),
                Some(id) => {
                    let id = u32::try_from(id).map_err(|_| format!("its `{key}` is too large"))?;
                    if usize::try_from(id).map_or(true, |id| id >= count) {
                        return Err(format!("its `{key}` is not one of its tokens"));
                    }
                    Ok(Some(id))
                }
            }
        };
        Ok(NamedTokens { bos: id("tokenizer.ggml.bos_token_id")?, eos: id("tokenizer.ggml.eos_token_id")? })
    }
}

impl Vocab {
    pub(super) fn from_metadata(metadata: &Metadata<'_>) -> Result<Self, String> {
        let model = metadata.string("tokenizer.ggml.model")?;
        if model == "llama" {
            return Self::sentencepiece(metadata);
        }
        if model != "gpt2" {
            return Err(format!(
                "its tokenizer is `{model}`, and Corvid reads byte-level BPE (`gpt2`) and SentencePiece (`llama`) tokenizers"
            ));
        }
        let pre_name = metadata.optional_string("tokenizer.ggml.pre")?.unwrap_or("default");
        let pre = PreTokenizer::ALL.into_iter().find(|pre| pre.name() == pre_name).ok_or_else(|| {
            format!(
                "its pre-tokenizer is `{pre_name}`, and Corvid splits text exactly as {} do for now",
                PreTokenizer::ALL.iter().map(|p| format!("`{}`", p.name())).collect::<Vec<_>>().join(" and ")
            )
        })?;
        let tokens: Vec<String> = metadata.strings("tokenizer.ggml.tokens")?.into_iter().map(str::to_string).collect();
        let mut ids = tokenizers::models::bpe::Vocab::with_capacity(tokens.len());
        for (id, token) in tokens.iter().enumerate() {
            let id = u32::try_from(id).map_err(|_| "it has more tokens than a token id can number".to_string())?;
            ids.entry(token.clone()).or_insert(id);
        }
        let merges = metadata
            .strings("tokenizer.ggml.merges")?
            .into_iter()
            .map(|merge| {
                merge
                    .split_once(' ')
                    .map(|(left, right)| (left.to_string(), right.to_string()))
                    .ok_or_else(|| format!("its merge `{merge}` is not two tokens"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let bpe = BPE::builder()
            .vocab_and_merges(ids, merges)
            .ignore_merges(pre == PreTokenizer::Llama3)
            .build()
            .map_err(|error| format!("its tokenizer cannot be built: {error}"))?;
        let mut tokenizer = Tokenizer::new(bpe);
        if pre == PreTokenizer::Qwen2 {
            tokenizer.with_normalizer(Some(NFC));
        }
        let split = Split::new(SplitPattern::Regex(pre.pattern().to_string()), SplitDelimiterBehavior::Isolated, false)
            .map_err(|error| format!("its pre-tokenizer cannot be built: {error}"))?;
        tokenizer.with_pre_tokenizer(Some(Sequence::new(vec![split.into(), ByteLevel::new(false, true, false).into()])));
        tokenizer.with_decoder(Some(ByteLevelDecoder::default()));

        // Control tokens such as `<|im_start|>` are one token each and are
        // left out of decoded text; user-defined ones are one token each.
        if let Some(types) = metadata.optional_counts("tokenizer.ggml.token_type")? {
            let added = |wanted: u64, special: bool| -> Vec<AddedToken> {
                types
                    .iter()
                    .zip(&tokens)
                    .filter(|(kind, _)| **kind == wanted)
                    .map(|(_, token)| AddedToken::from(token.clone(), special).normalized(false))
                    .collect()
            };
            tokenizer.add_special_tokens(&added(CONTROL, true));
            tokenizer.add_tokens(&added(USER_DEFINED, false));
        }

        let bos = Self::bos(metadata, tokens.len(), false)?;
        let named = NamedTokens::read(metadata, tokens.len())?;
        Ok(Vocab { tokenizer, tokens, bos, named })
    }

    /// The beginning-of-sequence token, when the file asks for it to start
    /// every input.
    /// `unstated` is the file's default when it does not say: llama.cpp adds
    /// the token for a SentencePiece tokenizer and not for byte-level BPE.
    fn bos(metadata: &Metadata<'_>, count: usize, unstated: bool) -> Result<Option<u32>, String> {
        let bos_id = metadata.optional_count("tokenizer.ggml.bos_token_id")?;
        let wants_bos = metadata.optional_bool("tokenizer.ggml.add_bos_token")?.unwrap_or(unstated);
        let bos = match (wants_bos, bos_id) {
            (true, Some(id)) => Some(u32::try_from(id).map_err(|_| "its `tokenizer.ggml.bos_token_id` is too large".to_string())?),
            (true, None) => return Err("it asks for a beginning-of-sequence token but names none".to_string()),
            (false, _) => None,
        };
        if let Some(id) = bos {
            if usize::try_from(id).map_or(true, |id| id >= count) {
                return Err("its beginning-of-sequence token is not one of its tokens".to_string());
            }
        }
        Ok(bos)
    }

    /// A SentencePiece tokenizer (`tokenizer.ggml.model = "llama"`: Llama 2,
    /// Mistral, Gemma, TinyLlama), built as Hugging Face's converter builds
    /// the model's own `tokenizer.json`: BPE whose merges come from the
    /// vocabulary's scores, with byte fallback for any character the
    /// vocabulary lacks, spaces written as `▁`, and `▁` before the text.
    fn sentencepiece(metadata: &Metadata<'_>) -> Result<Self, String> {
        use tokenizers::decoders::byte_fallback::ByteFallback;
        use tokenizers::decoders::fuse::Fuse;
        use tokenizers::decoders::sequence::Sequence as DecoderSequence;
        use tokenizers::decoders::strip::Strip;
        use tokenizers::normalizers::{Prepend, Replace, Sequence as NormalizerSequence};
        let tokens: Vec<String> = metadata.strings("tokenizer.ggml.tokens")?.into_iter().map(str::to_string).collect();
        let scores = metadata.floats("tokenizer.ggml.scores")?;
        if scores.len() != tokens.len() {
            return Err(format!("it scores {} tokens but has {}", scores.len(), tokens.len()));
        }
        // The order pieces merge in comes from their scores. A file whose
        // scores are all the same carries no order, and a guessed one splits
        // text differently from the model's own tokenizer.
        if scores.windows(2).all(|pair| pair[0] == pair[1]) {
            return Err(
                "its SentencePiece tokenizer gives every piece the same score, so the order its pieces merge in cannot be read from the file; use a conversion that keeps the scores".to_string(),
            );
        }
        let mut ids = tokenizers::models::bpe::Vocab::with_capacity(tokens.len());
        for (id, token) in tokens.iter().enumerate() {
            let id = u32::try_from(id).map_err(|_| "it has more tokens than a token id can number".to_string())?;
            ids.entry(token.clone()).or_insert(id);
        }
        let merges = sentencepiece_merges(&tokens, &scores, &ids);
        let unknown = metadata
            .optional_count("tokenizer.ggml.unknown_token_id")?
            .and_then(|id| tokens.get(usize::try_from(id).ok()?).cloned())
            .unwrap_or_else(|| "<unk>".to_string());
        let bpe = BPE::builder()
            .vocab_and_merges(ids, merges)
            .unk_token(unknown)
            .fuse_unk(true)
            .byte_fallback(true)
            .build()
            .map_err(|error| format!("its tokenizer cannot be built: {error}"))?;
        let mut tokenizer = Tokenizer::new(bpe);
        let space_prefix = metadata.optional_bool("tokenizer.ggml.add_space_prefix")?.unwrap_or(true);
        let replace = Replace::new(" ", "\u{2581}").map_err(|error| error.to_string())?;
        let normalizers: Vec<tokenizers::NormalizerWrapper> = if space_prefix {
            vec![Prepend::new("\u{2581}".to_string()).into(), replace.into()]
        } else {
            vec![replace.into()]
        };
        tokenizer.with_normalizer(Some(NormalizerSequence::new(normalizers)));
        let unspace = tokenizers::decoders::DecoderWrapper::Replace(Replace::new("\u{2581}", " ").map_err(|error| error.to_string())?);
        let mut decoders = vec![unspace, ByteFallback::default().into(), Fuse::default().into()];
        if space_prefix {
            decoders.push(Strip::new(' ', 1, 0).into());
        }
        tokenizer.with_decoder(Some(DecoderSequence::new(decoders)));
        // Unknown and control tokens (`<unk>`, `<s>`, `</s>`) are one token
        // each and are left out of decoded text; user-defined ones are one
        // token each.
        const UNKNOWN: u64 = 2;
        if let Some(types) = metadata.optional_counts("tokenizer.ggml.token_type")? {
            let added = |wanted: &[u64], special: bool| -> Vec<AddedToken> {
                types
                    .iter()
                    .zip(&tokens)
                    .filter(|(kind, _)| wanted.contains(kind))
                    .map(|(_, token)| AddedToken::from(token.clone(), special).normalized(false))
                    .collect()
            };
            tokenizer.add_special_tokens(&added(&[UNKNOWN, CONTROL], true));
            tokenizer.add_tokens(&added(&[USER_DEFINED], false));
        }
        let bos = Self::bos(metadata, tokens.len(), true)?;
        let named = NamedTokens::read(metadata, tokens.len())?;
        Ok(Vocab { tokenizer, tokens, bos, named })
    }

    /// How many tokens the vocabulary holds, added tokens included.
    #[cfg(feature = "llama-cpp")]
    pub(super) fn size(&self) -> usize {
        self.tokenizer().get_vocab_size(true)
    }

    pub(super) fn tokenizer(&self) -> &Tokenizer {
        &self.tokenizer
    }

    /// The text of token `id`, as the chat template names it.
    pub(super) fn token_text(&self, id: u32) -> Option<&str> {
        self.tokens.get(usize::try_from(id).ok()?).map(String::as_str)
    }

    pub(super) fn bos_text(&self) -> Option<&str> {
        self.bos.and_then(|id| self.token_text(id))
    }

    /// The text of the tokens the file names as a sequence's beginning and
    /// end, for a chat template's `bos_token` and `eos_token`.
    pub(super) fn named_bos_text(&self) -> Option<&str> {
        self.named.bos.and_then(|id| self.token_text(id))
    }

    pub(super) fn named_eos_text(&self) -> Option<&str> {
        self.named.eos.and_then(|id| self.token_text(id))
    }

    pub(super) fn encode(&self, text: &str) -> Result<Vec<u32>, String> {
        let encoding = self.tokenizer.encode(text, false).map_err(|error| error.to_string())?;
        let mut ids = encoding.get_ids().to_vec();
        // A template may already start the text with the token; it is
        // never doubled.
        if let Some(bos) = self.bos {
            if ids.first() != Some(&bos) {
                ids.insert(0, bos);
            }
        }
        Ok(ids)
    }

    pub(super) fn decode(&self, ids: &[u32]) -> Result<String, String> {
        self.tokenizer.decode(ids, true).map_err(|error| error.to_string())
    }
}

/// The merges Hugging Face's `SentencePieceExtractor` derives from a
/// SentencePiece vocabulary: every split of each piece into two pieces the
/// vocabulary holds, those of one piece ordered by the two halves' ids, and
/// all of them by the whole piece's score, highest first, keeping that
/// order among equal scores.
fn sentencepiece_merges(tokens: &[String], scores: &[f32], ids: &tokenizers::models::bpe::Vocab) -> Vec<(String, String)> {
    let mut merges: Vec<(f32, String, String)> = Vec::new();
    for (piece, score) in tokens.iter().zip(scores) {
        let boundaries: Vec<usize> = piece.char_indices().map(|(at, _)| at).skip(1).collect();
        let mut local: Vec<(u32, u32, String, String)> = boundaries
            .into_iter()
            .filter_map(|at| {
                let (left, right) = piece.split_at(at);
                Some((*ids.get(left)?, *ids.get(right)?, left.to_string(), right.to_string()))
            })
            .collect();
        local.sort_by_key(|(left, right, _, _)| (*left, *right));
        merges.extend(local.into_iter().map(|(_, _, left, right)| (*score, left, right)));
    }
    merges.sort_by(|a, b| b.0.total_cmp(&a.0));
    merges.into_iter().map(|(_, left, right)| (left, right)).collect()
}
