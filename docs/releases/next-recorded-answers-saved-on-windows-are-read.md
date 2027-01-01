# Recorded answers saved on Windows are read

## Fixed

- **A file in `answers/` that begins with a byte order mark is read.** Notepad can save one, and `Set-Content -Encoding utf8` in Windows PowerShell does. Its first line was refused as not being an answer.
- A file saved as UTF-16, as `>` in Windows PowerShell saves text, is told what it is and to be saved as UTF-8.
