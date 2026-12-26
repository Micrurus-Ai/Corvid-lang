# A package of several files builds offline

`corvid add` keeps every file of a package in the project's package cache, each by its own digest in `target/cache/packages/<sha256>.cor`: the entry, and each file of its own the entry imports. A build online stores any that are missing. So a project that uses a package of several files from an HTTP(S) registry builds with `CORVID_OFFLINE=1` and no registry:

```text
corvid add package @example/math@1 --registry https://registry.example/index.json
CORVID_OFFLINE=1 corvid run
```

Each cached file is checked on every build against the pin its importer carries (the entry against `Corvid.lock`). A changed file is refused, naming the digest it should have.

A file missing from the cache in offline mode is refused, naming the file and the cache path, with what to do: build once without `CORVID_OFFLINE`, or run `corvid add` for the package again.

Not covered yet: `corvid build --target web` bundles only a package's entry file.
