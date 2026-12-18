# Keep whitespace when comparing printed answers

A native program prints a line ending after its answer. On Windows, text output also turns every LF inside the answer into CRLF. Undo that conversion on Windows only, then remove one final LF. Trimming all trailing whitespace could hide a difference in the answer itself.
