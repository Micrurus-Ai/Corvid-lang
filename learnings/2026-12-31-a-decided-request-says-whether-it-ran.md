# A decided request says whether it ran

Approving or denying a request that is already closed answers `409 approval_already_decided`, with `status`, `ran` (`yes`, `no` or `unknown`) and a sentence. `unknown` means a server stopped while deciding it: check whether the work happened before anyone sends the request again.
