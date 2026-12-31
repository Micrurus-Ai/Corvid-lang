# A function missing from a Python file is seen at `corvid check`

If you import a function from your own Python file and its name is nowhere in that file, `corvid check` warns (`W0216`) and suggests the name you may have meant. It reads the file and does not run it, so it needs no Python.
