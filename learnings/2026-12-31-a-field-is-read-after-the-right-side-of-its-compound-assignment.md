# A field is read after the right side of its compound assignment

`bill.amount += bump(bill)` runs `bump` first and then reads `bill.amount`, in a built program as on the interpreter. When `bump` changes the same record, the sum sees the change. Before, a built program read the field first and lost what `bump` wrote.
