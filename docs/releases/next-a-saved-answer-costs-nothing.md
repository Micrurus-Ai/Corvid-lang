# A saved answer costs nothing

## Fixed

- **`corvid run` no longer charges a `@budget` for an answer a `cacheable` prompt had saved.** No model was asked, but it was charged by the size of the answer, so a run could stop where the built program went on.
- **A replay does not charge it either,** on `corvid run` or in a built program, so it no longer stops at a budget the recorded run stayed within.
- **The spending a run reports leaves it out.** On a model with no price, the cost a prompt declares was added for each saved answer.
