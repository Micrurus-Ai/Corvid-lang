# A page with no form left says it was done

**Status:** set aside until after the launch, 2026-12-31. A first version is on this branch (`a-page-with-no-form-left-says-done`), not reviewed and not run on a server.

## The problem

A form that was sent and accepted comes back to its page, which says "Approve: done." and puts focus back. The page script says it, and the script is sent only with a page that has a form. When the form was the last one there, nothing is said, focus goes to the top, and `#corvid-done` stays in the address. The review of #1484 found it, with `examples/review_desk`.

## What was found

The server cannot tell that a page is one a form came back to. Its `303` marks the address with a fragment, and a browser never sends a fragment.

## The version on this branch

Every page a person opens carries the page script in a program with an action. It is simple, and both servers do it by one function. It also changes the HTML of every page that has no form, for one notice, which is why it was set aside a week before the launch.

## To look at next

A mark the server can see, so that only the page a form comes back to carries the script. A query parameter would show in the address, in logs and in a shared link, and a page's own code could read it. A cookie that lasts a few seconds would be sent with other requests too, and could be read by another tab. Neither has been tried.
