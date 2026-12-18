# A test that checks the fallback answer runs quietly

A test can already say what it expects.

```corvid
test an_unknown_ticket_waits:
    answer = label("My printer is on fire")
    assert answer == "not triaged yet"
```

When a missing recording makes `try ... else` return that answer, keep the
notice with that particular result through a direct return or local binding.
A successful equality assertion against an independent value acknowledges
it, on either side. Comparing two fallback results does not. Print the
short notice once for each unacknowledged answer, including when setup or
an assertion fails. A passing test alone proves nothing about which path it
expected. Comparing the text of every answer would hide unrelated calls
with the same value.

Use the test runner's existing comparison. Do not evaluate either side a
second time or change the language. This is test reporting alone. Evals
keep the short notice and applications keep the full recording instructions.
A transformed result such as the length of an answer does not establish
that the fallback was expected.
