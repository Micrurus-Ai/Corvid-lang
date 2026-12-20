# A refused form keeps the words on its button

A form drawn with `form_for(place_hold, "Hold this book")` that the server refuses now comes back with "Hold this book" on its button, not "Place hold". This is true from `corvid serve` and from a built server alike. Each form that posts carries a hidden `corvid_form` field with its number, and the server finds that form's label in the program. A label worked out as the page is drawn, or a form posted without its number, gets the action's name as words, as before. A form that asks by `GET` carries no number.
