### A first-hour run on Linux found the quickstart's "connect a model" step broken

**Why now.** The first-hour audit waits on a current release. With the release build being repaired, I ran the audit's steps on Linux against a CLI built from `main`, in an empty home directory with no key, to find what could be found without an installer. The run is recorded as run 5 in the [audit results](../docs/proposals/first-hour-audit-results.md).

**Found: step 3 failed as written.** The quickstart said to set a provider's key and run `corvid run --live --record`. A key alone does not choose a model, so the run stopped with "no LLM model configured. Set CORVID_MODEL, …", which did not mention keys. A newcomer following the chapter word for word could not connect a model.

**The decision: do not pick a model from the key.** The easy fix is a default model per provider. Which model answers is a cost choice the author has not made, and a default that ages would send people to a model they did not choose at a price they did not see. So the chapter now sets the key and `CORVID_MODEL` together, and the error says both things to set and why a key does not choose a model. The alternative considered, a `default_model` written into the starter's `corvid.toml`, bakes one provider into every new project.

**Found: the refusal named the prompt twice.** Native code prefixes a prompt's failure with its name, and a missing recorded answer already opens with it. One function, `prompt_failure`, now writes that line for every native prompt failure and names the prompt once.

**Proof.** `asking_a_live_model_with_none_named_says_what_to_set` (both tiers), the doubled name asserted absent in the native first-run test, and a unit test of `prompt_failure`.

**Not covered.** The install step, and anything that depends on a release build's speed. The run is repeated against a nightly once one is published.

**Three tiers.** The first hour is every tier's front door; nothing here is specific to one.
