# 2026-12-01: a failed model call moves only where `corvid.toml` says

A model's `corvid.toml` entry can name where a failed call goes, in order: `fall_back_to = ["anthropic_deep"]`. Without it, a failed call fails, instead of moving on its own to some other configured model. A fallback that does not keep what the model declares it needs (its privacy tier, jurisdiction, capability, format or context) is refused when `corvid.toml` is read, naming what it breaks.
