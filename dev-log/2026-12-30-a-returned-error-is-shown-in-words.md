# A returned error is shown in words

An AI tester posted a form for a full shift on 30 December and was shown `{"fields":[2],"tag":"variant",...}`. The book says such a page has "the error's own words". That held for a `String` only.

`returned_error_detail` now writes each kind of error in words. Both servers, the page script's live answers and the plain failure page use this one function. A case's text is shown. Its other values are left out, since the public JSON lists them without names and a bare number says nothing.

**Not here.** The page still replaces the form, so what the person typed is gone; only a `Refused` draws the form again. An author cannot yet give a case a sentence of its own. Both are filed.
