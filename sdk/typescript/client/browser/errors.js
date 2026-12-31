// Typed errors for a Corvid application (slice 51l).
//
// An error a route or an action returns from its declared `Result` is
// not thrown: the generated call resolves to that `Err`, typed, and the
// caller matches on it. A `CorvidError` is every other refusal: input
// that does not fit, a caller who may not, a failure. It carries the HTTP
// status and the parsed body.
function serverWord(body, key) {
    const said = body && typeof body === "object" ? body[key] : undefined;
    return typeof said === "string" && said ? said : undefined;
}
/** The server's own words, so an error nobody caught says why. */
function serverWords(body) {
    return [serverWord(body, "error"), serverWord(body, "detail")].filter((said) => said !== undefined);
}
export class CorvidError extends Error {
    status;
    body;
    /**
     * @param status HTTP status code.
     * @param body Parsed error body, if the response was JSON.
     */
    constructor(status, body, message) {
        super([message ?? `Corvid request failed with status ${status}`, ...serverWords(body)].join(": "));
        this.status = status;
        this.body = body;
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
    get code() {
        return serverWord(this.body, "error");
    }
    /**
     * Each value the server refused, with the sentence to show beside its
     * field, whether the request was refused before the action ran or the
     * action itself returned a `Refused`. Empty for any other error.
     */
    get refused() {
        const listed = this.body && typeof this.body === "object" ? this.body.refused : undefined;
        return Array.isArray(listed) ? listed : [];
    }
    /** The variant tag of a typed error enum body, when present. */
    get tag() {
        if (this.body && typeof this.body === "object" && "tag" in this.body) {
            return String(this.body.tag);
        }
        return undefined;
    }
}
