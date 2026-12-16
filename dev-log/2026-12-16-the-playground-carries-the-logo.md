### The playground carries the Corvid logo

**Why.** The owner asked for the logo from the website on the playground. Its header had a plain black square where the mark belongs, and the browser tab a letter C.

**What this change does.** The header and the browser tab show the Corvid mark, taken from the website's `logos/corvid-mark.svg`. In the header it is drawn in the page's own ink and page colors, so it follows light and dark. It is inline in `index.html`, because the build copies only the files it names.

**Tested.** The header drawn in a real browser in light and in dark, and looked at: the mark sits at 28 pixels beside the name in both. On Linux, Chromium.

**Not tested.** The playground's own browser tests were not run again; nothing they hold changed (no test names the mark). Firefox and Safari. The tab icon by eye.

**Both tiers.** A page of the tool, not something a program does.
