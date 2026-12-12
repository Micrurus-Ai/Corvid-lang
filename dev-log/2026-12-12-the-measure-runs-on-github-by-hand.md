### The measure runs on GitHub, started by hand, with the keys already there

**Why.** The owner said on 2026-12-12 to use the provider keys the project already has. Those keys are repository secrets on GitHub; none is on a developer's machine, and none should be. So the measure with a real model runs where the key is: a workflow a person starts by hand.

**What changed.**
- *`.github/workflows/measure-actions-against-screenshots.yml`.* Started by hand only. It asks for the model and the most it may spend each time; neither has a default. It builds `corvid`, installs a headless browser and the provider's library, runs the scripted harness first so a broken harness is found before money is spent, then runs the measure with the model. The results are shown on the run's summary page and every run is kept as the artifact `measured`.
- *Three tests* hold the workflow: only a person starts it; the model and the limit are asked for and have no default; it publishes nothing.

**Decisions.**
- *Started by hand, never by a push or a schedule.* A paid run happens because someone decided it should, and said how much it may spend.
- *One at a time.* Two runs at once would each spend against its own limit.
- *The scripted run comes first in the same job.* It costs nothing and takes seconds.
- *Nothing is committed by the workflow.* The results are read, and committed by a person once they are the results to publish.
- *Three tiers.* Unchanged: the measure uses what a served board gives a person and an assistant.

**Tested.** The measure's unit tests pass (24, three new). The conversation was run through the provider's real library against a local server that answers as the provider does, in both arms: the model's own blocks, a thinking block included, go back unchanged; a board tool's result and a toolset member's result (with the toolset's name and a picture) are sent in the shape the provider's documentation gives; tokens and cost are counted from the reply. No model was called.

**Not tested.** The workflow has not run. The provider's own validation of the request is first met by the pilot.
