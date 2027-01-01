# Words of other languages are told Corvid's

## Fixed

- **A line written as Python, TypeScript or Rust writes it is told how Corvid does** (`E0065`): `let x = 1`, `class Point:`, `enum`, `async` and `await`, `String?` and `String[]`, `a ? b : c`, `f"..."`, `x**2`, `xs[0:2]`, a `for` inside a list, names for a call's values, `try:` with a block, `case`, `//` and more. So are `;`, `&&`, `||` and `!`, and names such as `print`, `len`, `null`, `True` and `now`. They were told what the compiler was looking for. No program that compiled is refused, and none of these words is reserved.
