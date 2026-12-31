# An action that takes a file is warned about

An action cannot be sent a file yet. `corvid check` says so where you write one (`W0705`). Take the file in a route, with `body Upload<Format>`, and call the action from there.
