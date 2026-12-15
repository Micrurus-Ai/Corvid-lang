### A built server's route answers a declared stop with serve's code

**Found.** An earlier change answered a stream's stop on a limit the program declared (an `@budget`, a token limit, a confidence floor, a timeout) with `corvid serve`'s own code. A route that answers whole did not get the same: its runner exited plainly, and the server answered `500 handler_failed`, where serve answers `500 budget_exceeded` with the declared amount. The design for actions in a built server needed the same path for `insufficient_authority`, which is how the gap showed.

**What changed.**
- The runner's stop path now answers every route's typed stop. `answer_stop` writes a stream's `failed` event as before. For any other route, it prints the stop's status, code and sentence as an answer envelope and gives the exit status the run ends with (`ANSWER_EXIT`).
- The sign-in answer's envelope is the same format, so `SIGN_IN_EXIT` became `ANSWER_EXIT`, and the wrapper relays both through one `relay_answer`.
- An untyped failure still ends the run plainly and is answered `handler_failed`, as serve answers it.

**Proof.** `native_routes`: an `@budget` agent called by a route that answers whole passes its budget on its second call, and both servers answer `500 budget_exceeded` with the same body.
