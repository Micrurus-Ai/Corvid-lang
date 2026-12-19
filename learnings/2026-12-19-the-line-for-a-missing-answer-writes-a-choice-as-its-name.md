# The line for a missing answer writes a choice as its name

When a prompt that returns a `choice` has no recorded answer, the line to paste now writes the answer as the option's name, as the book does:

```
{"asked":"Which course is this dish: \"soup\"","answer":"Starter"}
```

It used to write `{"fields":[],"tag":"variant","type":"Course","variant":"Starter"}`. That form is still read, so an `answers/` file written from an earlier line keeps working. A choice with an option that carries data is still written as the object. What a route or an action replies with has not changed.
