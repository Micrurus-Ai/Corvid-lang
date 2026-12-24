# Installing from source carries the Python plugin

When the installer builds Corvid from source (`--from-source`, or when no release archive fits your machine), it now builds the plugin that `import python` opens, and puts it in `lib/`, as a release archive does. Before, such an install had no plugin, so a program that imports Python could not run.
