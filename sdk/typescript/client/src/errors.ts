// Typed errors for a Corvid application (slice 51l).
//
// An error a route or an action returns from its declared `Result` is
// not thrown: the generated call resolves to that `Err`, typed, and the
// caller matches on it. A `CorvidError` is every other refusal: input
// that does not fit, a caller who may not, a failure. It carries the HTTP
// status and the parsed body.

/** One value a server refused: where it is, and why. */
export interface RefusedEntry {
  /** Where the value is, as `name` or `lines[0].sku`. */
  readonly path: string;
  /** The part of the request it came in, such as `body` or `query`. */
  readonly in: string;
  /** The words a form shows for the field. */
  readonly label: string;
  /** The sentence to show a person, beside the field. */
  readonly message: string;
  /** What was found, in words. */
  readonly found: string;
  /** The rule that refused it, as the program writes it. */
  readonly rule: string;
  /** Whether nothing was sent. */
  readonly missing: boolean;
  /** The value that was sent, when the server says it. */
  readonly value?: unknown;
}

function serverWord(body: unknown, key: "error" | "detail"): string | undefined {
  const said = body && typeof body === "object" ? (body as Record<string, unknown>)[key] : undefined;
  return typeof said === "string" && said ? said : undefined;
}

/** The server's own words, so an error nobody caught says why. */
function serverWords(body: unknown): string[] {
  return [serverWord(body, "error"), serverWord(body, "detail")].filter((said) => said !== undefined);
}

export class CorvidError extends Error {
  /**
   * @param status HTTP status code.
   * @param body Parsed error body, if the response was JSON.
   */
  constructor(
    readonly status: number,
    readonly body: unknown,
    message?: string,
  ) {
    super([message ?? `Corvid request failed with status ${status}`, ...serverWords(body)].join(": "));
    this.name = "CorvidError";
  }

  /**
   * The server's own name for the refusal, such as `not_granted`, or
   * `undefined` when it gave none. Two names answer a call sent again with
   * the same `Idempotency-Key`, both with status `409`:
   *
   * - `retry_in_progress`: the first call still runs. Wait, then send it
   *   again with the same key.
   * - `call_stopped_part_way`: the first call stopped before it answered
   *   and may have done part of its work. Tell the person so and look at
   *   what it did (`body.run` names its run when the server knows it).
   *   Only then send it again, with a new key.
   */
  get code(): string | undefined {
    return serverWord(this.body, "error");
  }

  /**
   * Each value the server refused, with the sentence to show beside its
   * field, whether the request was refused before the action ran or the
   * action itself returned a `Refused`. Empty for any other error.
   */
  get refused(): readonly RefusedEntry[] {
    const listed = this.body && typeof this.body === "object" ? (this.body as { refused?: unknown }).refused : undefined;
    return Array.isArray(listed) ? listed : [];
  }

  /** The variant tag of a typed error enum body, when present. */
  get tag(): string | undefined {
    if (this.body && typeof this.body === "object" && "tag" in this.body) {
      return String((this.body as { tag: unknown }).tag);
    }
    return undefined;
  }
}
