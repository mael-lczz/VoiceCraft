# Parakeet Ultra — notes from the model cards (2026-11-27)

Summary written from the public model cards; nothing copied. Re-check here instead of re-reading the cards.

## Repositories and licences
| Repo | Role | Licence |
|---|---|---|
| `nvidia/parakeet-tdt-0.6b-v3` | Original model (NVIDIA) | CC-BY-4.0 |
| `moondream/parakeet-ultra` | Post-trained version (Moondream), same architecture and tokenizer, 0.6 B params | CC-BY-4.0 |
| `FluidInference/parakeet-ultra-coreml` | Core ML conversion used by CraftVoice | CC-BY-4.0 (card says: same licence as upstream) |

Attribution required for all three (author, licence, link, changes: Core ML conversion, int8 encoder quantization).
Note: the card of the sibling repo `FluidInference/parakeet-tdt-0.6b-v3-coreml` mentions Apache-2.0 in its body but CC-BY-4.0 in its metadata. CraftVoice does not use that repo.

## Pinned revision
`FluidInference/parakeet-ultra-coreml` @ `95eaa59a39d4394f047a4dc5cce480388a60d1b6` (main, ~632 MB total).
Model files were added in commit `5656a47…` ("int8 encoder, iOS 17+"); the pinned commit only refreshed the card.

## Files
- `Preprocessor.mlmodelc/` — mel front-end (identical to v3)
- `Encoder.mlmodelc/` — FastConformer, int8 per-channel, ~595 MB, the only encoder variant
- `Decoder.mlmodelc/` — RNNT/TDT prediction network, fp16
- `JointDecisionv3.mlmodelc/` — single-step joint, fp16, does top-K (64) internally
- `parakeet_v3_vocab.json`, `parakeet_vocab.json` — v3 vocabularies (151 kB each)
- `config.json` (414 B)
- Files are already compiled (`.mlmodelc`), no `.mlpackage`.

## Contract (known)
- Audio: 16 kHz, mono, Float32 in [-1, 1].
- Encoder: input `mel` [1, 128, 1501] → output `encoder` [1, 1024, 188]. **Fixed 15 s window** (1501 mel frames, 8× subsampling → 188 frames ≈ 80 ms each).
- Minimum OS: macOS 14 / iOS 17.

## Contract (read from the model files at the pinned revision)
| Model | Inputs | Outputs |
|---|---|---|
| Preprocessor | `audio_signal` f32 [1, 240000], `audio_length` i32 [1] | `mel` f32 [1, 128, 1501], `mel_length` i32 [1] |
| Encoder | `mel` f32 [1, 128, 1501], `mel_length` i32 [1] | `encoder` f32 [1, 1024, 188], `encoder_length` i32 [1] |
| Decoder (2-layer LSTM, 640) | `targets` i32 [1, 1], `target_length` i32 [1] (=1), `h_in` f32 [2, 1, 640], `c_in` f32 [2, 1, 640] | `decoder` f32 [1, 640, 1], `h_out`, `c_out` f32 [2, 1, 640] |
| JointDecisionv3 | `encoder_step` f32 [1, 1024, 1], `decoder_step` f32 [1, 640, 1] | `token_id` i32 [1,1,1] (argmax over 8193), `token_prob` f32 [1,1,1], `duration` i32 [1,1,1] (argmax over 5), `top_k_ids` i32 / `top_k_logits` f32 [1,1,1,64] |

- Vocabulary: `parakeet_v3_vocab.json`, object `"id" → piece`, 8192 entries (ids 0–8191). **Blank id = 8192.** `▁` marks a word start. Special tokens (`<unk>`, `<pad>`, `<|…|>`) are dropped from text.
- TDT durations: index 0..4 → advance **0, 1, 2, 3, 4** encoder frames.
- Decoder start: token = blank (8192), h/c = zeros.
- 15 s window = 240 000 samples; one encoder frame = 80 ms (1 501 mel frames of 10 ms → 188 frames).
- Recommended compute units: CPU + Neural Engine (config.json).
- File list, sizes and SHA-256: `crates/models/data/parakeet-ultra.sha256` (19 files, 632 MB; README, .gitattributes and the duplicate `parakeet_vocab.json` are not downloaded).

## Performance reference
~127× real time on the Neural Engine (M-series, LibriSpeech test-clean), close to v3 (~129×). WER better than v3 on all 24 FLEURS languages.
