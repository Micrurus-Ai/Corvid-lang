import { csrfToken } from "./csrf.js";

export const liveActionsProtocol = "corvid.live.v2";
export const pageLive = Symbol.for("corvid.live.v1.page");
export type LiveInput = { json: unknown } | { form: string };

/** The server may have committed before the connection lost its reply. */
export class ActionOutcomeUnknown extends Error {
  constructor() {
    super("The action outcome is unknown. Check the current state before submitting again.");
    this.name = "ActionOutcomeUnknown";
  }
}

interface ActionChannel {
  callIfOpen(action: string, input: LiveInput): Promise<Response> | undefined;
  takesActions(): boolean;
}

/** The page's live connection, for calls to the page's own server. */
function pageChannel(baseUrl: string): Partial<ActionChannel> | undefined {
  if (typeof window === "undefined") return;
  const base = new URL(baseUrl || "/", location.href);
  if (base.origin !== location.origin || base.pathname !== "/" || base.username || base.password || base.search || base.hash) return;
  return (window as Window & { [pageLive]?: Partial<ActionChannel> })[pageLive];
}

/** Whether `callOnLivePage` would send an action now: the connection opens and closes, so ask each time. */
export function livePageTakesActions(baseUrl: string): boolean {
  return pageChannel(baseUrl)?.takesActions?.() ?? false;
}

/** Fall back only before sending. A rejected promise must never trigger another mutation. */
export function callOnLivePage(baseUrl: string, action: string, input: LiveInput): Promise<Response> | undefined {
  return pageChannel(baseUrl)?.callIfOpen?.(action, input);
}

interface Pending {
  resolve(response: Response): void;
  reject(error: Error): void;
}

/** Calls belong to a socket generation; subscriptions alone are restored after loss. */
export class LiveActionCalls {
  private next = 0;
  private readonly calls = new Map<number, Pending>();

  get pending(): boolean { return this.calls.size !== 0; }

  send(socket: WebSocket, action: string, input: LiveInput): Promise<Response> {
    const call = ++this.next;
    const text = JSON.stringify({ type: "call", call, action, input, csrf: csrfToken() });
    return new Promise<Response>((resolve, reject) => {
      this.calls.set(call, { resolve, reject });
      try { socket.send(text); }
      catch {
        this.calls.delete(call);
        reject(new ActionOutcomeUnknown());
      }
    });
  }

  receive(frame: { call?: unknown; status?: unknown; body?: unknown; run?: unknown; form_error?: unknown }): void {
    const { call, status, body, run, form_error } = frame;
    if (typeof call !== "number" || !Number.isSafeInteger(call) || typeof status !== "number" ||
        !Number.isInteger(status) || status < 200 || status > 599 || typeof body !== "string" ||
        (run !== null && typeof run !== "string") || (form_error !== undefined && typeof form_error !== "string")) throw new Error("Invalid live action reply");
    const request = this.calls.get(call);
    if (!request) throw new Error("Unknown live action reply");
    const headers = new Headers({ "content-type": "application/json" });
    if (run !== null) headers.set("corvid-run", run);
    const response = new Response(body || null, { status, headers });
    if (form_error !== undefined) Object.assign(response, { corvidFormError: form_error });
    this.calls.delete(call);
    request.resolve(response);
  }

  disconnect(): void {
    for (const pending of this.calls.values()) pending.reject(new ActionOutcomeUnknown());
    this.calls.clear();
  }
}
