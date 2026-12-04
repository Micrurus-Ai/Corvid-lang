# 2026-12-02: `traces:` belongs to the program, once

A program declares `traces:` once, in the file that serves. If a module it imports declares `traces:` too, the compiler refuses it (`E0723`) and names the module. Before, the module's declaration was quietly ignored, and only the program's own was ever read.
