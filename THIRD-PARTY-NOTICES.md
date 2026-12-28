# Notices for data and code from others

Corvid is under the licence in [`LICENSE`](LICENSE). Parts of it are data or code from other projects, used under their own licences. This page carries the notices those licences ask to travel with the data or code.

## Unicode data

What it covers:

- `crates/corvid-currency/src/cldr_money.txt`: how each locale writes money, written from the Unicode Common Locale Data Repository (CLDR), release 49.0.0, by `scripts/currency_table_from_cldr.py`. It is compiled into the `corvid` command and into every program `corvid build` makes.
- `crates/corvid-currency/tests/fixtures/icu4c-currency-reference.txt`: what ICU4C 79.1 prints from the same CLDR release, written by `scripts/currency_reference_from_icu4c.sh`. It is used by a test and is not part of a built program.
- The ICU4X crates Corvid links (`icu_locale_core`, and the `icu_*` crates other dependencies bring in), which carry Unicode data of their own and are under the same licence. Each release archive also carries every Rust dependency's own notices, these crates' among them, in `lib/corvid-rust-notices.txt`.

The notice, as the Unicode License v3 asks:

```
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2026 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.

SPDX-License-Identifier: Unicode-3.0
```

This page is carried at the top of every release archive and every installation, beside `LICENSE`. It covers the data Corvid's own source carries from others. The licences of the Rust crates a release is built from are in that release's `lib/corvid-rust-notices.txt`.
