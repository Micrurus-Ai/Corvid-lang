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
- **A branch untrusted content chose.** An imported agent that reaches an approval-requiring call cannot be called inside `if page.contains(...)` on an untrusted page (`E0119`), and neither can one of your agents that calls into a module to reach one. Decide on trusted data, or pass the value through `trusted(...)` where you have checked it.

An agent declared `-> Grounded<T>` can return an imported grounded tool's answer, directly or after a builtin method, as it can a local one.
