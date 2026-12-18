# Name a field for the person filling it in

Write `value_eur: Decimal shown as "Value (€)"` to put “Value (€)” on the form. The action still accepts the JSON key `value_eur`. An assistant reads the label in the field description.

Put any rule after the label, as in `copies: Int shown as "Number of copies" where between(1, 10)`. A refusal uses the same words the person saw on the form.
