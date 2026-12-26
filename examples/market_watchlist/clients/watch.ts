// Review a company, then watch it: what a page's own script would do.
// An error the action returns, such as a company that is already on the
// list, is its typed `Err`, holding the app's own sentence. Any other
// refusal is thrown as a `CorvidError`.
import type { CorvidClient } from "@corvid-lang/client";
import { Api } from "./generated/api";
import type { WatchRequest } from "./generated/types";

export async function watch(client: CorvidClient, company: string): Promise<string> {
  const api = new Api(client);
  const review = await api.review_company(company);
  if ("err" in review) return review.err;
  const request: WatchRequest = { company, alert_above: review.ok.average };
  const watched = await api.watch_company(request);
  if ("err" in watched) return watched.err;
  return `Watching ${watched.ok.company} above ${request.alert_above}`;
}
