# A page's script is sent as it is written

A server that finishes a page (writes its `page language`, links Corvid's look and the app's icon, adds the forms script) reads the page's tags as a browser does:

- what is inside a `script`, `style`, `textarea` or `title`, or inside a comment, is text, never a tag. A script that holds `"<html>"` or `"</head>"` reaches the browser exactly as written;
- a tag is read in any case. `</HEAD>` is the head's end, so a page written in capitals gets the language, the icon and the look, and `<STYLE>` is the page's own look, so Corvid's is not added on top.

`corvid serve` and a built server finish a page the same way.
