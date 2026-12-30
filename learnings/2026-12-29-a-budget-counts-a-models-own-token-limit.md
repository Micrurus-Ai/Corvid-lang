# A budget counts a model's own token limit

Put `max_tokens: 200` on a model and every prompt routed to it has a bounded answer: the request carries the limit, and `@budget` counts it while compiling. No prompt has to repeat it. A prompt's own `with max_tokens` still wins, larger or smaller.

A prompt that can go to one of several models is counted at the dearest of them, each at its own limit and price. If one declares no limit and the prompt sets none, warning `W0252` names that model.
