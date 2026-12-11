### A form takes a `Decimal` and an `Instant`

**Why.** Breadth-test findings 1 and 10: an expense form could not have an amount and a booking form could not have a time. Both examples took a `String` and parsed it by hand, so the type that said "money" was not in the form's record.

**What changed.**
- The checker admits `Decimal` and `Instant` as form fields. The server already read both from one form value with the type's own parser; only the control was missing.
- The interpreter's form renderer draws them, blank or holding a value: a `Decimal` as a text control with `inputmode="decimal"` and a digits pattern, an `Instant` as a text control whose placeholder shows the written form.
- Every refusal now lists the field types from one constant, and "is a Instant" became "is `Instant`".

**Decisions.**
- *A `Decimal` is not a `type="number"` control.* A number control may rewrite what was typed, and the point of `Decimal` is that `12.50` stays `12.50`.
- *An `Instant` is typed with its offset.* A `datetime-local` picker sends a time with no zone, and choosing one for the person would be a hidden default. The picker that sends the zone with the time is filed.
- *Only these two.* `Duration`, `ZonedTime`, `Currency`, `Locale`, `TimeZone` and `Bytes` stay refused by name until each has a control worth using; filed.

**Three tiers.** Backend: the route's record carries the real type, and bad text is a 400 naming the field before the handler runs. Frontend: the form is drawn from that one record. Assistant: an action with a `Decimal` input already took one as JSON; the form now matches.

**Tested.** Three tests serve a program and use it over HTTP: both forms' controls, a posted amount and time arriving typed (twice 12.50 is 25.00), and bad text refused with the field named. Two checker tests: the pair accepted, a `Duration` still refused with the new wording.

**Not tested.** No browser was opened: the pattern and the keypad hint are standard HTML but unseen here. Compiled (native) pages do not draw forms, as before.
