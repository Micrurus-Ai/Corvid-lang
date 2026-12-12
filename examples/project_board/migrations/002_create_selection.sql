-- Planned by `corvid migrate plan` from src/main.cor. Review before `corvid migrate up`.

-- Create `Selection`.
CREATE TABLE "Selection" (
    "person" TEXT PRIMARY KEY NOT NULL,
    "card" INTEGER NOT NULL,
    "revision" INTEGER NOT NULL
);

