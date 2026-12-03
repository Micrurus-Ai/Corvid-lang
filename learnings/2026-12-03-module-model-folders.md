# 2026-12-03: A local embedding model can live in its own module

A module can now import a local model folder and export agents that return `Embedding<minilm>`. Other files that use those agents see the folder's real model:

- if a file imports the same folder under another name, the vectors have the same type;
- a different folder's vectors are still refused, and the error names both models.
