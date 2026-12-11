# Notes with answers

Keep short notes, then ask a question about them. The answer is drawn from the notes that mention what you asked about, and it comes back with the notes it came from: `{"value": "...", "sources": [{"name": "Note[1]", ...}]}`. An answer that quotes nothing from the notes is refused.

```sh
corvid migrate plan
corvid migrate up
corvid serve
```

Open `http://127.0.0.1:8080/` to keep notes. Ask at `/ask?about=dentist&question=When+is+my+appointment%3F`.

It runs with no API key for one question: keep the note "The dentist appointment is on Tuesday at 3pm." as the first note, and ask the address above; `answers/answer.jsonl` holds that answer. Any other question is answered "the notes do not answer that" until you record an answer or set a provider's key, `CORVID_MODEL` and `CORVID_ANSWERS=live`. It is one of the applications of the [breadth test](../../docs/launch/breadth-test.md).
