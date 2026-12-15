# 2026-12-15: one page says what works today

Before you plan an application, read [What works today](../docs/reference/what-works-today.md). Each area is marked **Works**, **Preview** or **Not yet**, with where it runs: on `corvid serve`, in a native build, or in the browser.

Three limits worth knowing up front:

- A page's look is Corvid's own, or CSS you supply. There is no way to declare a look in Corvid yet.
- Corvid compiled for the browser (components, canvas, offline editing) is in preview.
- A program that uses forms runs with `corvid serve`; `corvid build` refuses it and says so.

Where your program needs something that is not built, the compiler names it. It does not fall back to something weaker.
