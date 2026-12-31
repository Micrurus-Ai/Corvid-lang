# Each stage of an adversarial prompt holds its inputs

## What it is

An `adversarial:` prompt asks three prompts in turn, and gives each the answers before it. A parameter's `where` rule on one of those prompts was not checked by the interpreter, though native code checked it. A proposal longer than the challenger's `len_between` allowed was sent to the model all the same. The most a call can cost is counted from that rule, so `@budget` could be passed.

Found by reading, in a review of #1613, and shown by a test.

## What changed

The three stages are asked by one function in place of three copies. It checks the inputs, asks, and charges the cost, as a direct call to the prompt does.

## Tested

See the pull request.
