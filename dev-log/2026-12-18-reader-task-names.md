# Explain the feature where a task number used to be

Short codes can also be model names, times and diagnostic numbers.
Check them in reader prose, including link labels. Keep link destinations
and code samples intact. For a duration, write “45 minutes” so it cannot
be mistaken for a task. The existing message checks still run.

The new check failed on 26 lines on the main revision tested. Ten came
from the error and guarantee references. I changed the descriptions that
produce those pages and regenerated them. Regenerating the function
reference produced no change. The book now explains the loops and prompt
roles a reader can use today. The connector reference describes when a
malformed reply can surface.

All five task-name tests passed after the edits, including the examples
from the report, links, code and ordinary words. I did not render the
pages in a browser. This checks the source readers see in Markdown.

Review caught a distinction that must survive removing the task name.
The dependency list in a deployment is incomplete and a complete list
is planned. The guarantee says both, and the readiness list records
how to check completeness. I also kept the plans for generic types
and response validation, and checked the stream wording against the
resume test that supplies the chunks already delivered.

The book test caught a lowercase “planned” above a future example.
I restored the visible **Planned** label and reproduced the failure
and the fix with the book's snippet tests.
