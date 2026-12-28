# A built server's pages are checked in a browser on a phone's width

The check that the pages Corvid generates work on a phone and with a screen reader now runs on a built server as well as on `corvid serve`. These pages include the sign-in, the action forms, the approval pages and the receipts. On both servers, no page scrolls sideways at 375 px, every control has a name a screen reader can say, and a sent form is announced.

One limit is known (readiness 756). On a phone, the development sign-in page can scroll sideways when the file it keeps its users in has a long path, as macOS temporary folders do. The page still works. The fix is to make Corvid's built-in look wrap a word that does not fit.
