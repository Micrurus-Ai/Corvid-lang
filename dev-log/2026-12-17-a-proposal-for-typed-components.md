# A proposal for typed components

2026-12-17. Market readiness item 46. A design only: [typed components](../docs/proposals/typed-components.md). No code changed.

## What was decided

- **Extend the component prototype,** not replace it. The reading counter keeps compiling, and its limits (one whole number, no parameters, a fixed step) are widened.
- **A click calls a declared `action` or changes the component's own state,** never both. A call to an action draws what `button_for` draws, so there is no second way to reach one.
- **A named change to browser state is a `change`, not an `action`.** The first draft called it an action. Desktop objected that the word would then mean both a checked server operation and an unchecked browser one, and it was renamed before posting.
- **A condition that mixes a prop and state is refused.** State conditions hide content that is already in the page, so `if can_edit and moving:` would send a person controls the author meant to withhold.
- **Browser code goes through the WebAssembly path that exists.** A component evaluated in JavaScript would be a second evaluator of Corvid.

## Found while reading

- `View` can be built from any string, so a program can put unescaped text in a page without writing `trusted_markup`. The proposal's second slice closes it.
- A child `if` becomes a browser condition in the parser, before types are known, so an ordinary `Bool` cannot decide a child today.
- A region that refreshes after an action reloads the whole page, which would lose a component's state. The fourth slice covers it.

## Tested

Not applicable: documentation only. The links in the proposal were checked to exist. The syntax was not compiled, since it is not built, and no outside reader has tried it.
