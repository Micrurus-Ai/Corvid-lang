### The film check needs no encoder

**What broke.** The recorder for the board film was merged with a CI step that ran it small and slow (#584). The step is in the launch-gates job, which runs after a pull request has merged. It failed there: `FileNotFoundError: ... 'ffmpeg'`. The runner has no `ffmpeg`. I had assumed it did and had only run the step on a machine that does. Main's late job was red from that merge until this one.

**What this change does.**
- `record_board_film.py --frames-only` draws every frame and holds every beat, and writes no film. CI uses it. What CI is there to hold (each beat happens, the code shown is still in the starter, both line counts can be taken) does not need the film encoded.
- Making the film without `ffmpeg` installed now says so in one sentence, with the flag to check the beats without it, in place of a traceback.

**Tested.** The frames-only run, as CI runs it: 324 frames, exit 0, the seven stills, no film. A full run with the encoder still writes the film.

**Not tested.** A machine with no `ffmpeg` at all; the frames-only path never looks for it.

**Slip, and what I changed in how I work.** A step added to a job that runs only after merge cannot be seen failing on the pull request. Before adding a step to CI, I now check what the runner has (or use only what an earlier step of the same job installs), and I read the late jobs of a merged pull request before starting the next task, not a round later.
