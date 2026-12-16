-- Planned by `corvid migrate plan` from src/main.cor. Review before `corvid migrate up`.

-- Create `Note`.
CREATE TABLE "Note" (
    "id" INTEGER PRIMARY KEY NOT NULL,
    "text" TEXT NOT NULL,
    "urgent" BOOLEAN NOT NULL,
    "revision" INTEGER NOT NULL
);

