# A long sum of money is checked quickly

## Fixed

- **`corvid check` could take minutes on a chain of sums of money.** Each line such as `b = a + a` doubled the time when the last one was shown with `format_currency`.
- **W0501 is no longer given for a total that a loop carries round through a second name,** when each amount in it is known to fit the currency.
