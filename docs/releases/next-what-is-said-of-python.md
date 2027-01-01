# What is said of Python

## Fixed

- **`corvid check --native` says when `corvid.toml` does not name a Python,** with the line to add. It said that it found nothing native code could not run, and the build then refused.
- **A Python function that returns `NaN`, a whole number past any range, or half of a character** is told so. The words were JSON's: "Out of range float values are not JSON compliant", "unexpected end of hex escape".
