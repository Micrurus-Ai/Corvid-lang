# Compare the text the program returned

The Windows comparison left a carriage return on a successful answer. Running the driver suite found the same problem in two form comparisons, including line endings inside the page. Both tests now share one reader. Undo the Windows output conversion, then remove exactly one printed newline. Keep spaces, earlier line endings and a lone carriage return. This changes only tests.

The new line-ending test and the existing interpreter and native comparison both failed on Windows before the change. All eleven blank-text and form tests passed after it. The rest of the driver suite passed in batches. The workspace checked and the corpus differed only on its deliberate failure. Other operating systems were not available.
