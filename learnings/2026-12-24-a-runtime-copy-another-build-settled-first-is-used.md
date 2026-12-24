# Two native builds at once on Windows no longer fail with "Access is denied"

When two `corvid build`s of the same version ran at the same moment on Windows, one could fail with "settle the copy of `...corvid_native_runtime.lib`: Access is denied". The copy it needed was already there, written by the other build. The build now uses that copy once it has checked it.
