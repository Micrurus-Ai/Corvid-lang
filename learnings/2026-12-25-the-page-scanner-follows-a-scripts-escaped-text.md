# A script that writes `<!--<script>` is still sent as it is written

A server that finishes a page reads a script's text as a browser does, including the escapes HTML gives it. After `<!--` in a script, `</script>` still ends the script; but after `<!--<script>`, the next `</script>` does not, and the script runs on to the one after it. So a script such as

```html
<script>let s = "<!--<script>"; let t = "</script><html></head>";</script>
```

is one script to a browser, and the server now reads it as one: the `<html>` and `</head>` inside it are its text, the language goes on the page's own `<html>`, and the script reaches the browser exactly as written.

`corvid serve` and a built server finish a page the same way.
