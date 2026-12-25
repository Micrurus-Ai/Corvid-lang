import { CorvidError } from "./errors.js";
import { withCsrf } from "./csrf.js";
import { fillPath, urlEncodedRecord } from "./path.js";

/** The request and response formats derived from a route in the application contract. */
export interface RouteShape {
  readonly params: readonly string[];
  readonly query: boolean;
  readonly body: "json" | "form" | "bytes" | "multipart" | null;
  readonly upload?: { readonly acceptedMime: readonly string[]; readonly maxBytes: number | null };
  /** Optional for callers using the original routeStream overload. */
  readonly response?: "json" | "html" | "stream";
  /** The status a returned `Err` is answered with (`422`, or `409` for a
   * conflict), when the route declares a `Result`: that answer resolves to
   * the `Err`, not a thrown `CorvidError`. */
  readonly returnedErrorStatus?: number;
}

export function multipartFile(file: File): FormData {
  const form = new FormData();
  form.append("file", file);
  return form;
}

export function prepareRoute(
  route: string, shape: RouteShape, args: readonly unknown[], defaults: Record<string, string>,
): { path: string; init: RequestInit } {
  const space = route.indexOf(" ");
  const method = route.slice(0, space);
  const values: Record<string, unknown> = Object.create(null);
  let next = 0;
  for (const name of shape.params) values[name] = args[next++];
  let path = fillPath(route.slice(space + 1), values);
  if (shape.query) {
    const query = urlEncodedRecord(args[next++]);
    if (query) path += "?" + query;
  }
  const headers = new Headers(withCsrf(method, defaults));
  // A program reading a route is fetching, not opening a page: an html
  // route then answers its part as written. A browser sets this itself
  // (and ignores it here); Node and other runtimes need it said.
  headers.set("sec-fetch-dest", "empty");
  if (shape.response === "stream" || shape.response === undefined) headers.set("accept", "text/event-stream");
  const value = args[next];
  let body: BodyInit | undefined;
  switch (shape.body) {
    case "json":
      headers.set("content-type", "application/json");
      body = JSON.stringify(value);
      break;
    case "form":
      headers.set("content-type", "application/x-www-form-urlencoded");
      body = urlEncodedRecord(value);
      break;
    case "bytes":
      headers.set("content-type", "application/octet-stream");
      body = value as Blob | ArrayBuffer;
      break;
    case "multipart": {
      const file = value as File;
      // Fetch gives a file with an empty type the octet-stream media type.
      const mediaType = (file.type || "application/octet-stream").split(";")[0].trim().toLowerCase();
      if (shape.upload && !shape.upload.acceptedMime.includes(mediaType)) {
        throw new CorvidError(0, { error: "unsupported_media_type" }, "File type is outside the declared upload policy");
      }
      if (shape.upload?.maxBytes != null && file.size > shape.upload.maxBytes) {
        throw new CorvidError(0, { error: "upload_too_large" }, "File exceeds the declared upload limit");
      }
      headers.delete("content-type");
      body = multipartFile(file);
      break;
    }
  }
  return { path, init: { method, credentials: "include", headers, body } };
}
