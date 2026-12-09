# 2026-12-09: write `Blue`, not `Color.Blue`

A variant is written on its own, in the file that declares its type and in any file that imports the type with `use`:

```corvid
import "./colors" use Color

agent main() -> Color:
    return Blue
```

`Color.Blue` and `Color.Shade(3)` are compile errors that tell you the form:

```
E0265: `Color.Blue` is not how a variant is written: write `Blue`
```

Before this, `Color.Blue` on an imported type compiled and then failed when run.
