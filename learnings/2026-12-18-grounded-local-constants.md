# Give a constant a name without losing sources

With `head = "Summary: "`, writing `head + doc` now keeps a grounded
document's sources just as the inline prefix does. The same rule works
for built-in methods when the name is bound once outside branches and
loops and never changed.
