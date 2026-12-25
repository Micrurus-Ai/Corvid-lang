# A declined call records why in its run

Market-readiness item 453, filed by #1339. The serve half.

## What was wrong

When a call an assistant asked for is ended without running, the shared deciding code
(`assistant_confirmations::decide`, `delegation_grants::revoke`) traces an
`assistant.confirmation` event: `declined` when the person declines it, `expired` when it is
decided past its 15 minutes, `revoked` when its grant has ended or the person revokes the grant.
`corvid serve` recorded these on its own process runtime, outside every run, and so too the
`delegation` events of a grant made or revoked. No run said a call had been declined.

A built server decides each in a runner process of its own, and `told` (and the grant runner's
`answered`) records the events in that runner's run. The new two-server test saw it: on a built
server each decision, and each grant made or revoked, is a run holding its events, but without a
`route.request`, and its answer does not name the run.

## Where the decision belongs

The brief suggested the held call's own run. That run ended when the held answer named it in
`Corvid-Run`, and serve then hands it to the declared collector (`export_finished`); on a built
server it lives in another process's file. Adding to it up to 15 minutes later would change a
run already read and sent. So the decision is recorded where it was made, in a run of the
request that made it, as #1339 records a confirmed call's confirmation in the run of the request
that confirmed it. The event names the held call (`confirmation`), so a reader joins the two.
This is also where a built server already records it, but for the request line.

The run's `route.request` names the request that was made, in the source's spelling, without the
id (the id is in the events): `POST /__confirmations/{id}/decline`, `POST
/__confirmations/{id}/confirm` (a confirm found too late), `POST /__delegations` and `DELETE
/__delegations/{id}`. A revoke that ends several calls records each `revoked` event in that one
run, after the grant's own `delegation` event, as the shared `revoke` orders them.

A request that recorded nothing (a decision refused `403`, an unknown id, a grant list) is no
run, as before.

## What changed

- `run_route::answer_in_its_run` opens the request's run under its label, records the events, and
  names the run in the answer, when there is anything to record. Without `traces:` it records on
  the process runtime, as every request does.
- `assistant_endpoint::decide` records what the shared deciding traced there when the call is
  ended without running. A confirmed call is still recorded in its own run (#1339).
- `delegations::answered` records a grant made or revoked there.
- The events are still built by the shared `assistant_confirmations::trace` and
  `delegation_grants`; what either server answers is unchanged but for the new `Corvid-Run`
  header on serve.

## Found

- A built server's decision and grant runs carry no `route.request`, and their answers do not name
  the run. Listed by name in the test (`BUILT_RUNS_WITHOUT_THEIR_REQUEST`), so it fails once a
  built server records them; filed for Mac in the pull request.
- No test could make a held call expire without waiting 15 minutes. The test sets the held call's
  end time in the past in the activity store both servers share, as a quarter of an hour going by
  would.

## Tested

See the pull request.
