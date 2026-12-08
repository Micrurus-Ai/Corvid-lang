# 2026-12-08: an imported tool keeps its effects

A tool, prompt or agent imported from another `.cor` file is now checked as it is in its own file.

```corvid
import "./web" as web

agent run(url: String) -> String:
    page = web.fetch_page(url)       # Tainted<String>: the tool is `data: untrusted`
    approve Pay(page, 100.0)
    return pay(page, 100.0)          # E0115: untrusted content cannot reach `pay`
```

Before, this compiled. If you upgrade and a program that imports a module stops compiling, the compiler is now applying a rule the module declared:

- **Untrusted results.** Pass the value through `trusted(...)` where you have checked it, as you would in one file.
- **Grounded results.** The value is a `Grounded<T>`; it still goes wherever a `T` is wanted.
- **Approval.** A tool whose effect has `trust: human_required` or `supervisor_required` needs `approve ToolName(...)` before the call, even when that effect is private to the module.

Known limit: an agent declared `-> Grounded<T>` cannot yet return an imported grounded tool's answer directly; the check that proves a source on every return path does not look into modules.
