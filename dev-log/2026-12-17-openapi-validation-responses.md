# Input refusals in OpenAPI

Project the common and located fields from the existing JSON builders so an action and a route use the same schema. Keep a declared 400 alongside it. The wire message belongs to each refused field. The whole response uses detail.

The live test failed on a missing 400 and the declared-error test lost the alternative before the change. All five serve_public_json and ten OpenAPI tests passed after. No native server, SDK generator or workspace suite ran.
