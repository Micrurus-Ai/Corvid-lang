# Handle a Python exception

Declare that a Python function can fail, and its exception is an `Err` you can match:

```corvid skip
import python "math" as math effects: pure:
    fn sqrt(x: Float) -> Result<Float, String>
```

`math.sqrt(-1.0)` is an `Err` that starts with `ValueError:`. A value is an `Ok`. Without `Result`, an exception stops the run, as before.

A missing module or function, and a value of the wrong type, always stop the run. They are mistakes in the program, not answers.
