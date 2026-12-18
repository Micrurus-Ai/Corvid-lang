# Check the commands in pages and in help

The reader test missed commands in plain fences and READMEs. It now
looks in every fence and in the example and benchmark READMEs. A
console prompt still separates a command from its output. A benchmark
assignment to a variable named corvid is data. The old check failed
both new page tests. The new one checked 414 commands, up from 355.

Rendering help from the same command table was cheap. Parsing 83
examples found an incorrect spelling of eval-drift, a public key flag
copied from another command and references missing required arguments.
The tests now pass with the corrected wording.

Parsing alone cannot show whether a first project runs. A separate
test reads the installation guide, runs the verification steps in a
temporary directory and checks the greeting. It passed with recorded
answers. It runs only the reviewed steps, without a shell. No installer
was downloaded and no live model was contacted.
