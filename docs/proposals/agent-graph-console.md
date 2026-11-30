# Agent graph in the developer console

Open `corvid dev examples/project_board/src/main.cor` to follow the board route into its page and the actions into their table operations. The compiler already supplies the ordered steps, branch paths and declaration references in `GraphDocument`. Embed that document beside the contract in the self-contained page so serving and exporting the console show the same graph.

Use nested ordered lists with connector lines. Each branch has separately labelled paths, including empty paths. Schedules link to the entry they run. An action lists the controls that use it and their source locations. Unreachable declarations stand apart from callable entries.

Reconstructing calls from action metadata would lose the checked step tree. Loading a separate diagram service would make a local export depend on a network connection. The developer view reads the compiler document locally. It adds no runtime route, assistant permission or action execution.
