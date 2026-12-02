# 2026-12-02: A cancelled `parallel:` arm never stops past an irreversible step

When one arm of a `parallel:` block fails, Corvid cancels the other arms that are still reversible. It now also finds irreversible tools an arm reaches through a lambda or a `parallel for` body.

Such an arm is treated as irreversible: it is not cancelled part way and runs to completion. Before, it could be stopped after the irreversible call had already happened.
