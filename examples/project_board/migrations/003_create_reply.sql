-- Planned by `corvid migrate plan` from src/main.cor. Review before `corvid migrate up`.

-- Create `Reply`.
CREATE TABLE "Reply" (
    "person" TEXT PRIMARY KEY NOT NULL,
    "text" TEXT NOT NULL,
    "revision" INTEGER NOT NULL
);

