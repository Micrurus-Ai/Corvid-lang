# Comparing grounded records and lists builds natively

`==` and `!=` on two grounded records, lists or options now build with `corvid build`, as they already ran under `corvid run`. The answer is a grounded boolean carrying both values' sources:

```corvid
a = describe(notes)
b = describe(notes)
same = a == b
```

Before, a built program was refused with "an operator whose result is a grounded number or boolean, on a grounded value other than a number, a boolean or a text".
