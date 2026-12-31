# A function a native prompt calls leaks nothing

In a program built with `corvid build`, each time a prompt's model called one of the functions the prompt was given, the text answer the model read was left allocated. A long conversation, or a server answering many of them, held more memory with every call. It is now let go once the model's answer is made. `corvid run` was never affected.
