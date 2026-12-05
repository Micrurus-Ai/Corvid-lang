-- Planned by `corvid migrate plan` from src/main.cor. Review before `corvid migrate up`.

-- Create `Desk`.
CREATE TABLE "Desk" (
    "owner" TEXT PRIMARY KEY NOT NULL,
    "document" TEXT NOT NULL,
    "reviewed" BOOLEAN NOT NULL,
    "personal_note" TEXT NOT NULL,
    "revision" INTEGER NOT NULL
);
