# 2026-12-03: PostgreSQL embedding columns are checked against the migration history

On PostgreSQL, the check that an embedding column holds the model a program reads it with now uses the migration history's `corvid_embedding_models` table. A database created before that table existed keeps working: its column comment is read until the next planned migration copies it into the record. New migrations no longer write column comments.
