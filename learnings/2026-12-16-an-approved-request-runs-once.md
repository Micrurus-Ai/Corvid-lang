### An approved request runs once

Approving runs the held request, then records the decision. While that happens, a second decision on the same approval is refused with `409 decision_in_progress`, at the same server or at another one sharing its data directory.

If a server stops while it is deciding, nobody can tell whether the request ran. The approval does not become pending again. Approving it answers `409 decision_interrupted`; denying it closes it. Check whether the request ran, deny the approval, and send the request again if it did not.

This holds for servers on one computer. Give servers on different computers a data directory each.
