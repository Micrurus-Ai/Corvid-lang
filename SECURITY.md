# Reporting a security problem

**Please do not open a public issue for a security problem.** A public report tells an attacker before it tells the people who can fix it.

## How to report

Report it privately on GitHub: open the repository's **Security** tab and choose **Report a vulnerability**, or go straight to [the private report form](https://github.com/Micrurus-Ai/Corvid-lang/security/advisories/new). Only the maintainers see what you write.

Say, as far as you can:

- what you found, and what someone could do with it;
- the smallest program or request that shows it;
- the Corvid version (`corvid --version`) and your system.

Do not include real keys, tokens or other people's data. A made-up value that shows the problem is enough.

## What happens next

- We answer within three working days to say we have it.
- We tell you whether we can reproduce it and what we plan to do.
- When a fix is released, the release notes describe the problem and thank you by name, unless you ask us not to.

## What counts

Anything that lets someone do what the program's author did not allow. For example: reaching an action or a route without the permission it requires; acting as another person or in another tenant; reading a value marked as a secret; getting past an approval; a signed build that does not do what its signature claims; a model's input reaching a place the source did not declare.

Corvid is before 1.0. The newest release is the one that receives fixes.

The [security model](docs/security/model.md) says what Corvid promises and what it does not.
