-- SPDX-License-Identifier: Apache-2.0
-- One row for each report: one copy of an app on one day it was used.
CREATE TABLE reports (
  day TEXT NOT NULL,              -- when it arrived, UTC
  country TEXT,                   -- of the connection; the address itself is not kept
  app TEXT NOT NULL,
  version TEXT NOT NULL,
  os TEXT NOT NULL,
  os_version TEXT NOT NULL,
  arch TEXT NOT NULL,
  language TEXT NOT NULL,
  host TEXT,                      -- SynckHub only
  computer TEXT,                  -- Folio and SynckHub PDF only: a random number they share on one computer
  first INTEGER NOT NULL,
  first_this_week INTEGER NOT NULL,
  first_this_month INTEGER NOT NULL,
  age_weeks INTEGER NOT NULL,
  days_used INTEGER NOT NULL,
  traits TEXT NOT NULL,           -- JSON: name to word
  counts TEXT NOT NULL            -- JSON: name to number
);
CREATE INDEX reports_by_day ON reports (day, app);
CREATE UNIQUE INDEX one_a_day ON reports (computer, app, day);  -- rows without a computer never clash
