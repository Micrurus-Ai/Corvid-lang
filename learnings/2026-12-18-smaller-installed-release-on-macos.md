# A smaller Corvid on macOS

2026-12-18

The macOS release no longer carries compiler data that no build reads. On Apple silicon the download goes from about 229 MB to 87 MB, and the installation from about 670 MB to 245 MB. `corvid build`, `corvid run` and the editor work as before, offline included.

Linux got the same change on 2026-12-17. Windows is still about 770 MB installed. Making it smaller needs a different tool, and it is on the list.
