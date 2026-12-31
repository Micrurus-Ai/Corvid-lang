# A NUL in text names its column

PostgreSQL stores no text with a NUL character. A request with one is refused at the door, but a model or a Python function can still hand one over. Take it out before you save it: `text.replace("\0", "")`. The failure says so, and names the column.
