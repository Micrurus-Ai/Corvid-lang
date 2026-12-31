# A reviewer reads exactly what is asked

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**Text in an approval can no longer be made to look like another request.** A quote inside a value looked like the end of the value, so a requester could write a text that read as different values to the reviewer. Quotes are now shown as `\"`, and characters that cannot be seen, or that reverse how a line reads, are shown as their number, such as `\u{202e}`.

**Who is affected:** programs with `@approval` whose `approve` shows text that the requester writes.

**What to do:** nothing in the source. If requesters are not trusted, look again at approved requests whose text holds quotes.
