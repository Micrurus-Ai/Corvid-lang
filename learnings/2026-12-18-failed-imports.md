# Fix a missing import at its source

When Corvid cannot load an import, it reports that failure once and
keeps quiet about uses of its alias. An alias you never imported still
gets its own error.
