# A field written by its name alone is owned

A record built with a field written by its name alone, `Card { title }`, now works in a built program as on the interpreter. Before, text placed that way could be released while the record still held it, and the program stopped with an error about a value that is not live.
