# 2026-12-01: `requires:` chooses among the models a program declares

A prompt with `requires: <capability>` now runs on the cheapest model that has the capability, among the program's own `model` declarations as well as `corvid.toml`'s, as the documentation always showed. A declared model needs a `provider:` and `name:` to be chosen, and its declared price ranks it. A `corvid.toml` entry of the same name overrides it.

If a model a provider bills has no price, a `requires:` prompt that could choose it does not compile (`E0261`), because "cheapest" cannot rank an unknown price. Embedding, speech, image and transcription models are never chosen.
