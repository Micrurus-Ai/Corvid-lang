# A library answers a failed step on an item with an error

In a built library (`corvid build --target=cdylib`), a step on a list's item or a map's value that fails, such as `laps[0] /= 0`, and failed arithmetic on grounded numbers are the call's runtime error, as `corvid run` stops with one. The program that loaded the library keeps running. See [the CLI reference](../docs/reference/cli.md).
