# A grounded refusal says its line

`corvid build` refuses a grounded value used in a way native code does not build yet, such as reversing a list of grounded numbers. The refusal now says where, as every other refusal does:

```text
… a list method other than … on a list of grounded numbers … (in `main`, line 7)
```

The line is given for a program of one file. With imports, the agent is named and the line is not yet.
