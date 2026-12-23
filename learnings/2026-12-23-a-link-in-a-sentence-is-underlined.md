# A link in a sentence is underlined

Corvid's look now underlines links. Before, a link was drawn in the accent colour and underlined only under the pointer, so a link in a sentence, such as `ui.paragraph([ui.inline_text("Read "), ui.link("the guide", "/help"), ui.inline_text(" first.")])`, was told from the words around it by its colour alone. A person who does not see that colour could not find it.

A link in a page's navigation (`ui.navigation`) is still drawn without a line until the pointer is on it: what it is, is plain from where it is. Focus is shown as before, by the outline.

Pages look different: every link outside a navigation now has a line under it. A page that brings its own styling (`ui.styled_page`) is not changed.
