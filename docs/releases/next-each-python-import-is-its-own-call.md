# Each Python import runs the function it names

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

**Two imports that read alike no longer run each other's function.** `import python "./helper"` in two folders names two files. If both had a function of the same name, the program ran one file's function for both, and gave no error. The same happened when a program imported one function twice with different return types or effects. Each import now runs what it names, with the effects it declares.

Such calls also have names of their own in a trace and in an approval:

```text
python:./helper.total as helper in main.cor
python:./helper.total as helper in lib/second.cor
```

**A module under nested folders with no `__init__.py` is found.** `google.cloud` packages are laid out so. The check before a program starts stopped with `KeyError`, although Python could import the module.

**A built program checks every module it imports.** `corvid run` refuses to start without an imported module, even one the program never calls. A program made by `corvid build` started anyway. It now refuses in the same words.

## Who is affected

A program in which two imports write the same module and function and are not the same call. Its answers can change, because one of the two was running the wrong function.

Every other call to Python keeps its name.

A built program that imports a module it never calls, on a machine without that module.

## What to do

Look at the results a program with two such imports gave before, if you relied on them.

Install the module a built program names, or take the unused import out.

A trace of a program with two such imports, recorded by an earlier release, has the old name for both calls, so it does not replay on the program as compiled now. Record it again.
