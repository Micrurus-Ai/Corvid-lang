# An index past the end reads the same on both engines

A built program, or a compiled library called from a host, that indexes a list past its end now stops with the interpreter's words:

```text
corvid: runtime error: index 3 out of bounds for list of length 1
```

It used to say `corvid: list index 3 out of bounds for length 1`. The status a library call returns, `CORVID_CALL_RUNTIME_ERROR`, is unchanged; only the sentence a person reads is.
