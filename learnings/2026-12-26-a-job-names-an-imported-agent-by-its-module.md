# A job names an imported agent by its module

A durable job of an agent from an imported module is named by the module and the agent: `counting.nightly` for `nightly` in `counting.cor`, `lib/counting.nightly` for one in `lib/counting.cor`. An agent of your program's own file keeps its plain name, `nightly`.

So when your file and a module both declare `nightly`, each job runs the agent it names:

```corvid
import "./counting" use nightly as overnight

agent nightly(label: String) -> String:
    return "root " + label

schedule "0 2 * * *" zone "UTC" -> overnight("tick"):
    missed: run once
    retries: 0
```

`corvid schedule run` says `schedule registered: ... -> counting.nightly(1 arg)`, and each fire runs `counting.cor`'s `nightly`. To enqueue a job of it by hand, name it the same way: `corvid jobs enqueue --task counting.nightly`. This works the same with the interpreter and with `[jobs] run = "native"`.

Before, both engines ran the first agent called `nightly`, your file's, for a job of either, with no error.

A job stored by an earlier release still runs. A plain name finds your file's agent, or the one imported agent of that name. If two modules declare it and your file does not, the job fails and says which names to use: `` `nightly` is an agent of more than one module (`counting.nightly`, `reports.nightly`); enqueue the job by one of those names ``.
