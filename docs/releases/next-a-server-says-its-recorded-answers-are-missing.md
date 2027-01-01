# A server says that its recorded answers are missing

## Fixed

- **A server whose folder of recorded answers is not there says so when it starts.** It said that models were answered from the folder, and each question then had no answer. With `try ... else`, every record quietly got the other value. This happens when a built server is copied without `target/bin/answers/`.
