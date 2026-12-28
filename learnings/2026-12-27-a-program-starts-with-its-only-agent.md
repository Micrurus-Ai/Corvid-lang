# A program starts with its only agent, whatever calcs and modules it has

`corvid run` and `corvid build` start a program with its agent named `main`, or else with its only agent. Calcs, actions and the agents of an imported module are not counted. So a program with one agent and a helper `calc`, or one that imports a module of agents, now starts with that agent, on the interpreter and in native code alike. A file whose only declaration is a `calc` is no longer run as a program; write an agent named `main` that calls it.
