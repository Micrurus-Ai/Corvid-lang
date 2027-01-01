# Palette

This example demonstrates use of the published `@trial/color-picker` component.
It is intentionally not a standalone project: its source imports the package
from a registry, so `corvid check examples/palette/src/main.cor` cannot resolve
it without a package lock.

From the Corvid repository root, using a locally built compiler:

```sh
cargo build --locked -p corvid-cli
python3 scripts/verify_picker_package.py --cli target/debug/corvid
```

The verification script publishes the picker from `examples/storefront` to a
disposable local registry, creates a project, installs and locks the package,
and copies this example's source there before checking and running it. To keep
that generated project, supply `--work-dir` with a path that does not yet exist.
No hosted registry account or credentials are needed.

The example compilation gate reports this setup requirement separately. It
checks that the standalone compiler still reports the missing package lock;
it does not run the full verification script in CI.
