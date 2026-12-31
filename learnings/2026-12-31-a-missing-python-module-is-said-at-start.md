# A built program says when Python it imports is missing

A built program that imports a Python module and never calls it used to start without a word when the module was missing, where `corvid run` on the interpreter refuses. It now warns as it starts, naming the module and how to install it, and runs. A release on or after 2027-06-30 will refuse to start it. Remove an import you do not use, or install the module.
