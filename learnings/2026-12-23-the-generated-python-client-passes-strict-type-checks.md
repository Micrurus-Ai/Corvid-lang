# The generated Python client passes strict type checks

The `models.py` that `corvid generate sdk --language python` writes now passes `mypy --strict` and pyright, so it can be added to a project that runs either one.

Run the command again to get the new file. Your calls do not change.

Your own code gains from it too. A checker now knows the variants of a sum type and the type each method gives back:

```python
shipment = Shipment.Shipped("post", 3)   # was reported as an unknown name
```

After a field is renamed in the Corvid source and the client is written again, the checker points at each line of your Python that still uses the old name.
