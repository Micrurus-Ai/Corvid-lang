# A generated client offers no file call a server refuses

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A generated client no longer offers a call that sends a file to an action.** No server takes a file in an action yet. The TypeScript client sent `{}` in the file's place, and nothing said so. Now an action that needs a file has no method, in TypeScript and in Python, and the command that writes the client names it. An action whose file may be left out keeps its method, and in TypeScript a file given to it is refused before anything is sent, as Python already did.

## What stopped compiling

A TypeScript program that calls such a method, once you write its client again. Every one of those calls was refused by the server. A type checker says the same of a Python program.

## What to do

Take the file in a route, with `body Upload<Format>`. The route can call the action.
