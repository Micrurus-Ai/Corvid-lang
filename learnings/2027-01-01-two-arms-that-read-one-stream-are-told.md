# One stream, two arms

Each item of a stream goes to one reader. Hand one stream to two arms of a `parallel:` block and they share its items, as timing has it; `corvid check` warns (`W0903`). Read it into a list first when both need every item.
