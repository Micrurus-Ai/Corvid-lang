# Python is given exact amounts

A `Decimal` you pass to an imported Python function is a `decimal.Decimal` there, inside records, lists and maps too, and the function may return one. Compare it with a number (`cost == 12`), since comparing it with text is false without an error, and multiply it by a `Decimal` rather than a `float`. See [calling Python](../docs/guides/ffi-python.md#type-bridging-runtime-contract).
