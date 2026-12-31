// SPDX-License-Identifier: Apache-2.0
// Receives the daily report of the apps and keeps it as one row. The sender's
// address is neither stored nor logged.

const MAX_BYTES = 64 * 1024;
const MAX_ENTRIES = 1000;
const NAME = /^[a-z0-9_-]+(\.[a-z0-9_-]+)*$/;
const VERSION = /^[0-9]+(\.[0-9]+){0,3}$/;
const COMPUTER = /^[0-9a-f]{32}$/;
const HOST = /^[a-z0-9-]+(\.[a-z0-9-]+)+$/;

const text = (value, form, most) => typeof value === "string" && value.length <= most && form.test(value);
const whole = (value, least, most) => Number.isInteger(value) && value >= least && value <= most;
const oneOf = (...allowed) => (value) => allowed.includes(value);
const flag = (value) => typeof value === "boolean";
const entries = (good) => (value) =>
  value !== null && typeof value === "object" && !Array.isArray(value) &&
  Object.keys(value).length <= MAX_ENTRIES &&
  Object.entries(value).every(([name, item]) => text(name, NAME, 80) && good(item));

const FIELDS = {
  v: oneOf(1),
  app: oneOf("folio", "pdf", "synckhub"),
  version: (value) => text(value, VERSION, 20),
  os: oneOf("macos", "windows"),
  os_version: (value) => text(value, VERSION, 20),
  arch: oneOf("arm64", "x64"),
  language: (value) => text(value, /^[a-z]{2,3}$/, 3),
  first: flag,
  first_this_week: flag,
  first_this_month: flag,
  age_weeks: (value) => whole(value, 0, 104),
  days_used: (value) => whole(value, 1, 28),
  traits: entries((value) => text(value, NAME, 40)),
  counts: entries((value) => whole(value, 1, 1e9)),
};

/** Whether a report has every field of version 1, and nothing else. */
export function fits(report) {
  if (report === null || typeof report !== "object" || Array.isArray(report)) return false;
  // SynckHub always has a host and never a computer; the other apps never have a host.
  const { host, computer, ...rest } = report;
  if (report.app === "synckhub" ? !text(host, HOST, 253) || "computer" in report : "host" in report) return false;
  if ("computer" in report && !text(computer, COMPUTER, 32)) return false;
  return Object.keys(rest).every((name) => Object.hasOwn(FIELDS, name)) &&
    Object.entries(FIELDS).every(([name, good]) => good(rest[name]));
}

/** The body, or null when it is larger than a report can be. */
async function read(request) {
  const parts = [];
  let size = 0;
  for await (const part of request.body ?? []) {
    size += part.byteLength;
    if (size > MAX_BYTES) return null;
    parts.push(part);
  }
  return new Blob(parts).text();
}

const answer = (status) => new Response(null, { status });

export default {
  async fetch(request, env) {
    if (new URL(request.url).pathname !== "/v1") return answer(404);
    if (request.method !== "POST") return answer(405);
    const sender = request.headers.get("cf-connecting-ip") ?? "";
    if (!(await env.LIMIT.limit({ key: sender })).success) return answer(429);

    const body = await read(request);
    if (body === null) return answer(400);
    let report;
    try {
      report = JSON.parse(body);
    } catch {
      return answer(400);
    }
    if (!fits(report)) return answer(400);

    // A report that comes again on the same day has all of the earlier one, and replaces it.
    await env.DB.prepare(
      `INSERT OR REPLACE INTO reports (day, country, app, version, os, os_version, arch, language, host, computer,
         first, first_this_week, first_this_month, age_weeks, days_used, traits, counts)
       VALUES (date('now'), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    ).bind(
      request.cf?.country ?? null, report.app, report.version, report.os, report.os_version,
      report.arch, report.language, report.host ?? null, report.computer ?? null, +report.first, +report.first_this_week,
      +report.first_this_month, report.age_weeks, report.days_used,
      JSON.stringify(report.traits), JSON.stringify(report.counts),
    ).run();
    return answer(204);
  },
};
