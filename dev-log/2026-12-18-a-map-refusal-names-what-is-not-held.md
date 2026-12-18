# A map refusal names what is not held, and points where

**What.** A program whose map a built program cannot hold was told "native maps require String, Decimal, time, currency, locale or Bytes keys and Int, String, text-held scalar, record, List or Option values of supported types". That used the code generator's term, named neither the map nor the part not held, and, for a map in an agent's signature, gave no place at all. The diagnostic's marker sat on the file's first line for every native-build refusal.

Now:

```
[E1001] error: `main.cor` cannot be built as native code yet
    ╭─[main.cor:10:1]
 10 │ ╭─▶ agent main() -> Map<Bool, Int>:
    ...  a `Map<Bool, Int>` has `Bool` keys, and a built program's map keys are `String`, `Decimal`,
         `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale` or `Bytes` (in `main`, line 10)
```

**How.**
- **The message.** `corvid_codegen_cl::native_map_refusal` writes it. It lists the kinds a map holds by filtering the language's plain types through the same two rules `native_string_map` applies (`held_key`, `held_value`), so the message cannot drift from them. The constant it replaces is gone.
- **Who uses it.** The native-ability scan uses it, naming types as the program declares them. So does the code generator's own refusal for a map type, which now also passes its span instead of an empty one.
- **The place.** A map in an agent's signature now records the agent and its span. `NativeRefusal::place_in` is the one rule for where a refusal is: `describe` uses it for the line in the message, and the build's diagnostic uses it for the marker. Every native-build refusal that has a place now points at it.
- **Grounded maps.** A grounded map read native code does not run says what it needs (a held map with `String` keys, read by a `String` key) and what it got.

**Tested.**
- A unit test pins both shapes of the message, keys and values.
- `build_default_target` holds the whole sentence, the agent and line, and the marker at `main.cor:10:1`.
- `native_table_reads` holds the new words.
- Also run: `demo_project_defaults`, and the `corvid-driver` unit tests (287).

**Not tested.** The grounded-map wording has no test of its own.
