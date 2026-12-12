### The playground's opening example shows a recorded run

**Why.** The playground checks a program and does not run it. A visitor who reads a task board in one file is owed some sight of what it does when served. Running Corvid in a browser is months away; a recording of the real program, held to it by a test, can be shown now, provided it is never passed off as a run of what the visitor typed.

**What changed.**
- *A recorded session in the tour catalog* (`corvid_tour_catalog::RecordedSession`): the model answer the session ran on, and each request with the reply the program gave. The opening example has one of four steps: the board starts empty; a card is added and numbered; a goal is planned, the model's recorded answer arriving as a typed list and becoming cards; a card with no title is refused by the rule on the type.
- *A test that holds it* (`corvid-cli`, `the_opening_example_runs_as_recorded`). It makes a project from the example's source exactly as the catalog holds it, plans and applies its migration, serves it with the session's answers and no provider key, sends each request and compares every status and body.
- *The page shows it* under the program as "When it runs", labelled as recorded, and only while the text is the example as written. One keystroke or a suggested edit hides it; "Put it back" shows it again.
- *The browser checker's example list carries it* (`ExampleMeta.session`), documented in the examples contract with the `edits` field that was missing there.

**Decisions.**
- *Hidden beside an edit, not relabelled.* A recording next to a program the checker has just refused reads as that program's output whatever the label says. The proposal's rule is that recorded output is never presented as the visitor's program's; hiding is the form of that rule a reader cannot misread.
- *Held, not regenerated.* The replies are written in the catalog and a test fails when the program stops giving them. A script that rewrote them on every run would show whatever the program did, including a regression.
- *The model answer is part of the recording and is shown as recorded.* The label says a recorded answer stood in for a model.
- *Three tiers.* The session crosses all three in four requests: a table, a route and a model's typed answer. Nothing new is offered to an assistant.

**Found and filed.** A plain choice goes out over JSON as a four-field object (`{"fields":[],"tag":"variant","type":"Column","variant":"Planned"}`) where any caller expects `"Planned"`. The session leaves out a step listing the cards because of it. Filed as market readiness item 120; it changes the wire format and needs a proposal.

**Tested.** The session test passes, and fails when a recorded reply is changed. The catalog's tests hold that each step names a route the program declares and each answer a prompt it declares. The page check holds that the run is shown for the example as written and for nothing else. The browser test holds the same in a real page: shown on opening, hidden after a suggested edit, shown again when put back, hidden after one keystroke, absent for an example without one.

**Not tested.** Only one example has a session. The session is recorded against the interpreter's server, the only one that serves tables today. Nobody outside has read the page.
