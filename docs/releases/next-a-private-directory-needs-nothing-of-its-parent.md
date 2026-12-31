# A private directory needs nothing of its parent

## Fixed

- **A server keeps traces and uploads in a directory whose parent it cannot write in,** such as a volume mounted into a container with a read-only disk. It refused to start with "cannot create a file in" and the parent's name.
