# A grounded refusal says its line

`corvid build` refuses a grounded value used in a way native code does not build yet, such as assigning through a list slot chosen by a grounded index. The refusal now says where, as every other refusal does:

```text
… a slot chosen by a grounded index assigned to … (in `main`, line 7)
```

The line is given for a program of one file. With imports, the agent is named and the line is not yet.
