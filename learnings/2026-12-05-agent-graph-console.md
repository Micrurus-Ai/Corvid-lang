# 2026-12-05: the agent graph in the developer console

Run `corvid dev examples/project_board/src/main.cor` and open the printed address. Under **Agent graph**, follow `move_card` to `Card.get` and `Card.save`, or follow `GET /` into the board page. Each step shows its source location. To keep a self-contained copy, add `--out board-console.html`. The console renderer `emit_dev_console_with_graph` accepts the compiled graph alongside the contract and AI metadata.

