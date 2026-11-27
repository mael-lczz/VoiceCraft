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

## Contract (to read from each `.mlmodelc/metadata.json` at implementation time)
Preprocessor input/output names; decoder inputs (token, LSTM h/c state shapes) and outputs; joint output names (token id/score, duration index); TDT duration set (expected [0,1,2,3,4]); blank id and vocab size (expected 8192 + blank).

## Performance reference
~127× real time on the Neural Engine (M-series, LibriSpeech test-clean), close to v3 (~129×). WER better than v3 on all 24 FLEURS languages.
