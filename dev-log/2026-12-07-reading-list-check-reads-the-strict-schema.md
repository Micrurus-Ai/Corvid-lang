### The reading-list check read a schema shape OpenAI is no longer sent

**Found.** After the three release fixes ([a week of failed release builds](2026-12-06-release-build-broken-for-a-week.md)), an unpublished release run on the fix branch passed on five of six platforms, both macOS builds included, which proves the Metal link fix. Windows x64 got one step further and stopped in `scripts/verify_reading_list.py` with `KeyError: 'oneOf'`.

**Cause.** Since 2026-12-01 the OpenAI adapters send a reply schema in the form OpenAI's strict mode accepts (`openai_strict`): a sum type's variants under `anyOf`, each named by a one-value `enum`. The check still read `oneOf` and `const`. The product was right and the check was stale; it runs only in the release build, which nobody was reading.

**Fix.** The check reads the shape that is sent. It asserts the exact form, not either form, so a later change to what a model is shown fails it again.

**Proof.** The whole check, run here against a CLI built from `main` (`verify_reading_list.py --http-only`): exit 0, through the suggestions, the extraction jobs, the restart and the replay. A second unpublished release run is started to show Windows x64.

**Filed already:** the release run reporting its own failures (roadmap, launch section).
