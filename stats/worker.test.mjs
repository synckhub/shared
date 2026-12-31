// SPDX-License-Identifier: Apache-2.0
// node --test stats/worker.test.mjs
import assert from "node:assert/strict";
import test from "node:test";
import { fits } from "./worker.js";

const report = {
  v: 1, app: "folio", version: "1.0.0", os: "macos", os_version: "27.0", arch: "arm64", language: "es",
  first: false, first_this_week: true, first_this_month: false, age_weeks: 3, days_used: 12,
  traits: { theme: "dark", memory_gb: "16" },
  counts: { "command.bold": 14, "open.docx.under_1s": 3 },
};

test("takes a report, and a host only from SynckHub", () => {
  assert.ok(fits(report));
  assert.ok(fits({ ...report, app: "synckhub", host: "hub.example.com" }));
  assert.ok(!fits({ ...report, app: "synckhub" }));
  assert.ok(!fits({ ...report, host: "hub.example.com" }));
});

test("takes the random number of the computer, but never from SynckHub", () => {
  const computer = "0123456789abcdef0123456789abcdef";
  assert.ok(fits({ ...report, computer }));
  assert.ok(!fits({ ...report, computer: "Ana's MacBook" }));
  assert.ok(!fits({ ...report, computer: null }));
  assert.ok(!fits({ ...report, app: "synckhub", host: "hub.example.com", computer }));
});

test("refuses what could hold a text or a name", () => {
  assert.ok(!fits({ ...report, id: "5f2c" }));
  assert.ok(!fits({ ...report, counts: { "open.Annual Budget.xlsx": 1 } }));
  assert.ok(!fits({ ...report, traits: { theme: "Ana Ruiz" } }));
  assert.ok(!fits({ ...report, counts: { "command.bold": "many" } }));
  const { language, ...without } = report;
  assert.ok(!fits(without));
  for (const other of [null, [], "report", 1]) assert.ok(!fits(other));
});
