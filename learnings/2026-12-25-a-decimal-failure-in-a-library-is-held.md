# A `Decimal` failure in a library is handed to its host

In a library built with `corvid build`, a `Decimal` operation that fails is now handed back to the host as a runtime error, as an `Int` overflow already was, and the host keeps running. This covers a remainder by zero, and a result that needs more than 38 significant digits.

Before, such an operation stopped the host's process, unless a method call such as `.round_half_even(2)` came right after it.
