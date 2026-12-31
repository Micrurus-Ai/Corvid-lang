# A row read after an approval is the row as it is

## Fixed

**A request that reads a row before an `approve` and reads it again after gets the row as it is then.** The second read could answer with the row as it was when the request was asked. An account whose holder was renamed while the request waited could be checked under the new name and paid under the old one. Approvals already decided are not changed: if your program reads the same row on both sides of an `approve`, look at what it wrote for rows that changed while a request waited.
