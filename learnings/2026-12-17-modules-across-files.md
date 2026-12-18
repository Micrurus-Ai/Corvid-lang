# Compare the same modules on both execution paths

A public calculation can return an alias declared in a third file. In the parcel example, `import "./money" as money` and `money.Coins` let both execution paths follow the price. With `use Coins` the caller can lose the type, tracked in [#881](https://github.com/Micrurus-Ai/Corvid-lang/issues/881). Source mocks replace calls in tests only.
