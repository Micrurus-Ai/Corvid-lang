# A budget counts every model a call can reach

When `corvid.toml` says a failed call moves to another model (`fall_back_to`), `@budget` counts the dearest model the call can reach, at the prices that file gives, before the program runs. A deployment with a different file is held by the same budget while it runs, and its server publishes the bound worked out from its own file.

A model from an imported module is counted by its own price, and an `adversarial` check by what its three stage prompts cost.
