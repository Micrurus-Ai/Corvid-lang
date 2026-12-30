# A returned refusal uses the form's own label

Four of five AI testers met this on 30 December: the page called one field by two names, "Book title" beside the control and "Title" in the list of refusals.

A `Refused` holds the Corvid name of the field whose rule was asked, often a table's column or a small type made for the rule. The label of that field is not what the person read either. What they read is the label in the request's own input, so the answer now looks the name up there and uses that field's label and JSON key. The input's fields travel in `ReturnedErrorStatus`, which `corvid serve` makes from the program and a built server carries in its route table, so both answer from the same facts. This also settles 1129.

**Considered:** carrying the asked field's own `shown as` in the `Refused`. It would add a field to a built-in record that programs match on, and it would still be wrong whenever the two types label the field differently.

The reference contradicted itself about the label and gave a wrong rule for the `error` code. Both are corrected.

**Tested:** one program on both servers, as JSON and as a posted form, with the rule on another type and a field with a JSON key.
