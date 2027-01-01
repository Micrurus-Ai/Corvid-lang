import { CorvidError } from "./errors.js";

/**
 * `value` as the JSON a call sends. JSON has no file: `JSON.stringify`
 * writes one as `{}`, so the call would go out without it and nobody would
 * be told. A file is refused here, before anything is sent.
 */
export function jsonText(value: unknown): string {
  return JSON.stringify(value, (key, held: unknown) => {
    if (held instanceof Blob || held instanceof ArrayBuffer) {
      const where = key ? `\`${key}\` is` : "The input is";
      throw new CorvidError(0, null, `${where} a file, which cannot be sent as JSON, so the call was not made. Send it to a route that takes the file`);
    }
    return held;
  });
}
