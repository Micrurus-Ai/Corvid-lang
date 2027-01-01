# A wrong number of values is shown at its call

Readiness item 619 said an imported type built with the wrong number of fields is underlined at the wrong place. Trying each kind of call showed more. Given no value at all:

- a calc, an agent, a prompt or a tool was underlined at the first line of the file, whatever stands there;
- a record or a choice of this file was underlined at its declaration;
- one from another file was underlined at whatever stood at the declaration's position, in the wrong file.

**Cause.** The error was placed at the call's first value, and each place that checks a call had its own answer for a call with none.

**Fix.** One answer, `place_of_a_wrong_count`: the first value, or the call itself. The checker holds the call it is checking while it checks it, so a call inside another is underlined and not the one around it.

**Left out of 619:** a note that names the type's declaration. The message already gives the name and how many values it takes.

**Tested.** On Linux: thirteen calls with no value, of each kind, in this file and from another, each underlined as the call it is; calls inside calls; and calls given some values but not enough. Eleven of the thirteen were seen underlined elsewhere on the build of 31 December; the two imported agents were not tried there. The checker's tests and the driver's library tests. **Not tested:** the editor, which draws the same position.
