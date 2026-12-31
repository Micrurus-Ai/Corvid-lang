# One odd byte does not end a server's log

## Fixed

- **A built server goes on after a library or a program used from Python writes a line that is not UTF-8.** A program that Python starts can write such a line; on Windows an accented letter from it is enough. From then on nothing Python wrote reached the log until the server was started again, and on Linux a request whose Python wrote there was answered `500`. What a Python function prints or logs itself never caused it.
