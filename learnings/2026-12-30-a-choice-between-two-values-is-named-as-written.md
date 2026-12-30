# A choice between two values is named as it is written

When native code cannot run one side of `a if condition else b`, `corvid check --native` and `corvid build` now say so in words that fit what you wrote:

```text
a choice between two values (`a if condition else b`, or a `match` on a `Bool`) where the value when it is true calls a method, which native code does not run there yet
```

Before, they called it "a `match` on `Bool` whose `a literal` arm calls a method in its body", which is how the compiler holds it, not how it is written.
