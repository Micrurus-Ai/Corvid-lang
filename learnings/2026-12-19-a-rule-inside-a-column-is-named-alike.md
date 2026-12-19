# A built program names a broken rule inside a record column as `corvid run` does

When a stored row is read and a rule inside a record held by one of its columns refuses the value, a program built with `corvid build` now stops with the same sentence as `corvid run`:

```
column `part` of table `Item`: at `sku`: expected a value the calc `valid_sku` accepts, which decoding cannot check yet, found "SKU-1"
```

Before, the built program said ``a stored `Item` row breaks `Item.sku` …``, naming a field the row does not have. A rule written on the column itself is reported as before: ``a stored `Item` row breaks `Item.copies` must be …``.
