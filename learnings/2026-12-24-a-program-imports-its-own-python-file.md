# A program imports its own Python file by path

Write the path, and Corvid finds the file. You no longer set `PYTHONPATH`:

```corvid-fragment
import python "./python/crunch" as crunch effects: pure:
    fn total(values: List<Int>) -> Int
```

The path is read from the folder of the Corvid file that names it. `corvid check` tells you when the file is not there. A name without `./` or `../`, such as `numpy`, is still an installed module.

The Python file can use installed modules, but not another Python file beside it yet. It must be inside your project. [Calling Python](../docs/guides/ffi-python.md#your-projects-own-python-file)
