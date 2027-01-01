# An assignment goes through fields and indexes in a built program

## Fixed

- **`corvid build` takes `bill.rows[0] = 4`, `orders[i].paid = true` and the same with `+=` and the other operators.** It refused an assignment whose path went through a field and an index together, and `corvid run` ran it.
- **`corvid build` takes `words[0] += "s"` and `by_name["ana"] += "s"`:** text added to text in a list or a map.
