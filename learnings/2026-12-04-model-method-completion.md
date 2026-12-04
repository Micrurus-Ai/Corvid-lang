# 2026-12-04: the editor suggests only what a model can do

In the editor, type a declared model's name and a dot to see its available methods. A model with `speaks: wav` offers `speak`, and `transcribes: true` adds `transcribe`. A model that declares none of these offers nothing, because prompts route to it and it has no methods to call.
