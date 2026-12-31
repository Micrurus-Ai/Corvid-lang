# A long sum of money is checked quickly

## What it is

Where an amount is shown with `format_currency`, the checker works out how many digits after the point it can have, by following the names it is made of. A name was worked out again for each time it is written, so a chain such as `b = a + a`, `c = b + b` took twice as long for each line more. On a build from before the change `corvid check` took 0.75 seconds for 16 such lines, 10 for 20 and 40 for 22. Thirty would have taken hours. The editor runs the same check while a person types.

Found by reading, in a review of #1227.

## What changed

- **Each name is worked out once.** What was found is kept with the guesses it leans on, and dropped when one of them changes. Before, it was kept only when it leaned on none, and every name but the last one leaned on the ones around it.
- **There is a most,** 100,000 names worked out for one call, after which the answer is "not known". That is a warning and never wrong.
- **An amount that a loop carries round through a second name is known.** `x = total + fee` and `total = x` in a loop was reported as having no bound, because the second name was given up on before the first one's value was known. A warning that was not true is gone.

## Tested

On Linux: the 827 unit tests of `corvid-types`. Two are new. One is a chain of sixty sums, on its own and carried round a loop, is known to fit in dollars, and both are checked within five seconds. The other is a total of 20,000 amounts, each under its own name, held to a time in proportion to one of 2,000. The first version of this change took 13 seconds for it, because it looked through every kept answer for each name; the review of the pull request found that, and a guess now names what leans on it. The times above are one run each on a 4-core WSL host, on 2026-12-31. A loop round one, two and four such sums was given W0501 on that build.

## Not tested

The most names worked out, 100,000, is not reached by a test. Windows and macOS.
