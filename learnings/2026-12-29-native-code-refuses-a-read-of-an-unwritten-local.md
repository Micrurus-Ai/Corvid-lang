# A built program never reads a name nothing gave a value

The checker refuses a read of a name that some path leaves without a value (`E0275`). Native code now holds the same line on its own, on the compiled program: if some path in an agent would read a local before anything writes it, `corvid build` and `corvid run` refuse to build that agent. The refusal names the local and the agent and says it is an internal compiler error, a fault in Corvid and not in your program.

Before, such a read in a built program gave `0`, an empty text or the empty list, and the program carried on. No program the checker passes is refused: the guard is there for a fault in the compiler, so that it shows as a refusal and never as a wrong answer.
