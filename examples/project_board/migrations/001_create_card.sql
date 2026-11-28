-- Planned by `corvid migrate plan` from src/main.cor. Review before `corvid migrate up`.

-- Create `Card`.
CREATE TABLE "Card" (
    "id" INTEGER PRIMARY KEY NOT NULL,
    "title" TEXT NOT NULL,
    "column" JSON TEXT NOT NULL,
    "position" INTEGER NOT NULL,
    "revision" INTEGER NOT NULL
);

-- `Card`: index (position) for the queries in `board_page`.
CREATE INDEX IF NOT EXISTS "Card_by_position" ON "Card" ("position");

