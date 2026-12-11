// mcp-rs's use of the shared loader: its key prefixes are redacted, and its id routes group by template.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const source = readFileSync(new URL("../src/rum.js", import.meta.url), "utf8");
const loader = await import(`data:text/javascript;base64,${Buffer.from(source).toString("base64")}`);
globalThis.location = { host: "mcp.example", origin: "https://mcp.example" };
const KEY = "Zm9vYmFyYmF6cXV4MDEyMzQ1Njc4OWFiY2RlZmdoaWo";

function server_error(url, status = 500, method = "POST") {
  const event = { type: "error", error: { source: "network", type: "Error", message: "failed", resource: { url, method, status_code: status } } };
  assert.equal(loader.rum_scrub(event, {}, {}), true);
  return event;
}

test("this server's keys are redacted in free text, and the redaction is idempotent", () => {
  for (const prefix of ["mcpk_", "mcpc_", "mcpa_", "mcpr_"]) {
    const input = `issued ${prefix}${KEY} for workspace ws1`;
    const expected = "issued [redacted] for workspace ws1";
    assert.equal(loader.rum_redact(input), expected);
    assert.equal(loader.rum_redact(expected), expected);
  }
  assert.equal(loader.rum_redact("mcpk_short stays"), "mcpk_short stays");
});

test("write routes group by template, not by the opaque id", () => {
  const one = server_error("/manage/keys/0123456789abcdef0123456789abcdef/revoke?cursor=c42", 409);
  const two = server_error("/manage/keys/fedcba9876543210fedcba9876543210/revoke", 409);
  assert.equal(one.context.route, "/manage/keys/*/revoke");
  assert.equal(one.context.url, "/manage/keys/0123456789abcdef0123456789abcdef/revoke?cursor=c42");
  assert.equal(one.error.fingerprint, two.error.fingerprint);
  assert.notEqual(one.error.fingerprint, server_error("/manage/keys/0123456789abcdef0123456789abcdef/revoke", 500).error.fingerprint);
  assert.notEqual(one.error.fingerprint, server_error("/api/manage/keys", 409, "GET").error.fingerprint);
});
