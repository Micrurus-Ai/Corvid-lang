# The outsider test

Market readiness, item 37. One of the checks run before every release.

**What it answers.** Can a developer who has never seen Corvid install it and build a small real application from the public documentation alone, and how long does it take?

**Status.** The protocol below is ready. No round has been run: it needs five outside developers, and finding and asking them is the owner's to do. The results table at the end is empty until then. The dry run the last section asks for (someone from the project building the brief's application from the public documentation) has not been done yet either; it comes first.

## Why this test

Everything else in the launch checklist is checked by people who already know Corvid. They know which page has the answer, which error means what, and which feature is not finished. A newcomer knows none of that, and a newcomer is who a launch reaches. This test finds what we can no longer see.

## Who takes part

Five developers per round. Each one:

- has built a web backend in Python or TypeScript;
- has never used Corvid and has not read its source or talked to someone who built it;
- uses their own computer. Across a round, at least one each of Windows, macOS and Linux.

Use five new people each round. Someone who has done it once is no longer an outsider.

## What the moderator does

One person from the project runs each session, by video call with the participant's screen shared, or in the same room.

1. Send the brief (next section) at the start of the session, not before.
2. Start a timer when the participant opens the brief.
3. Watch and take notes. **Do not help.** No hints, no "try the other page", no explaining an error. If the participant asks a question, say: "Use whatever a stranger would have: the README, the docs, the tool's own messages, and the web."
4. Note every stuck point as it happens (see "What is recorded").
5. Stop at two hours, finished or not. An unfinished session is a result, not a failure of the participant.
6. Ask the participant to fill in the feedback form straight away.

The moderator may step in for one thing only: something outside Corvid that would end the session, such as the participant's network going down. Note it and do not count the time.

## The brief

Give the participant exactly this, and nothing else.

---

### Build a small help desk with Corvid

Thank you for helping. We are testing Corvid, not you. If something is confusing, that is the result we are looking for. Please think aloud as you work.

**Your task.** Using only what is public (start at https://github.com/Micrurus-Ai/Corvid-lang), install Corvid and build a small help desk application that does the following.

1. **Takes a ticket.** Someone can submit a ticket with their name and a message. A ticket with an empty name or an empty message is refused, saying which one.
2. **Stores it.** Tickets are kept in a database and are still there after the program is restarted.
3. **Triages it with AI.** Each new ticket is labelled Low, Normal or Urgent by a model. You do not need an API key; use whatever the documentation offers for running without one.
4. **Needs approval for one thing.** Closing a ticket as "refunded" must not happen until a person approves it.
5. **Has a web page.** A page in a browser lists the tickets with their labels and has a form that submits a new one.
6. **Has one test.** One automated test of your own that passes.

**You are done** when you can show all six working on your computer. Stop after two hours even if you are not done.

**Rules.** Use any public source: the documentation, the tool's own help and error messages, web search, an AI assistant. Please do not ask the person watching for help, and do not ask anyone from the project.

---

## What is recorded

For each participant, in a file `docs/launch/outsider-test/round-<N>/<participant-number>.md` (a number, never a name):

| Record | How |
|---|---|
| System | Operating system and version; editor |
| Time to a working install | From opening the brief to the first Corvid command that succeeds |
| Time to each of the six parts | When each was first shown working; "not reached" otherwise |
| Total time | To all six, or "stopped at two hours" with how many were done |
| Every stuck point | See below |
| Where they looked | Each page, command or search they used to get unstuck, in order |
| Assistants used | Whether an AI assistant was used, and whether its Corvid answers were right |

**A stuck point** is any stretch of more than three minutes without progress, or any moment the participant says they do not know what to do next. For each one, record:

- what they were trying to do;
- what they saw: the exact error message or the page they were on;
- what they tried, in order;
- how it ended: what got them moving, or that they gave up on that part;
- how long it took.

Do not record names, faces, voices, employers or anything else that identifies a participant. Ask before recording a session, and delete the recording once the notes are written.

## The feedback form

The participant answers these right after the session, in their own words.

1. What were you doing when you were most stuck?
2. Which error message or documentation page was the least helpful? What did you expect it to say?
3. Which one was the most helpful?
4. What did you expect Corvid to do that it did not?
5. Was there a moment you would have given up if you were doing this on your own time? When?
6. Compared with building the same thing in the stack you normally use, was this faster, slower or about the same? Why?
7. Would you use Corvid for a real project today? What would have to change first?
8. Anything else we should know?

## What happens to the findings

Within two working days of a round:

1. **Every stuck point becomes an issue** in the repository, titled by what the person was trying to do, with the notes from "What is recorded". Two participants stuck at the same place are one issue that says so.
2. Each issue is marked as one of: a bug, a missing or wrong document, an unclear message, or a missing feature.
3. A stuck point that stopped a participant finishing is fixed before the next release. The others are placed on the market-readiness list.
4. The round's summary is added to the table below.

A round is not a pass or a fail. The numbers that matter are how many of five finished, the median time, and whether the same stuck point appears twice.

## Rounds

| Round | Date | Corvid version | Finished (of 5) | Median time to finish | Median time to install | Stuck points filed |
|---|---|---|---|---|---|---|
| 1 | not yet run | | | | | |

## Before running a round

- The version under test is installed the way the README says, from published binaries. A round run against a build from source does not test the install.
- Someone from the project has built the brief's application from the public documentation at that version, so that every part is known to be possible. If a part is not possible, the brief is not changed: that part is fixed first.
- The moderator has read "What the moderator does" and will not help.
