# A library no longer swallows a failure passed on in a match arm

`?` inside a `match` arm or guard passes a failure on from the agent that wrote it. A built library used to end only the arm there: the failure became the arm's value and the agent went on, so it could return a success where `corvid run` returns the failure. A library now stops the agent there and returns the failure, as `corvid run` does.
