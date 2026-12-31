-- SPDX-License-Identifier: Apache-2.0
-- What the reports of the last 30 days say.

-- Active copies each day, and those new to the app, the week and the month.
SELECT day, app, count(*) AS active, sum(first) AS new,
       sum(first_this_week) AS first_this_week, sum(first_this_month) AS first_this_month
FROM reports WHERE day >= date('now', '-30 days') GROUP BY day, app ORDER BY day DESC, app;

-- Active copies each week, from its Monday, and each month.
SELECT date(day, '-6 days', 'weekday 1') AS week, app, sum(first_this_week) AS active, sum(first) AS new
FROM reports WHERE day >= date('now', '-84 days') GROUP BY week, app ORDER BY week DESC, app;
SELECT substr(day, 1, 7) AS month, app, sum(first_this_month) AS active, sum(first) AS new
FROM reports GROUP BY month, app ORDER BY month DESC, app;

-- Computers with Folio, with SynckHub PDF, and with both.
SELECT apps, count(*) AS computers FROM (
  SELECT group_concat(DISTINCT app) AS apps FROM (SELECT computer, app FROM reports
    WHERE computer IS NOT NULL AND day >= date('now', '-30 days') ORDER BY app) GROUP BY computer
) GROUP BY apps;

-- Who stays: copies active in a week, by the age of the copy.
SELECT date(day, '-6 days', 'weekday 1') AS week, app, age_weeks, sum(first_this_week) AS active
FROM reports WHERE day >= date('now', '-84 days') GROUP BY week, app, age_weeks ORDER BY week DESC, app, age_weeks;

-- Where and on what.
SELECT app, version, os, arch, country, sum(first_this_month) AS active
FROM reports WHERE day >= date('now', 'start of month')
GROUP BY app, version, os, arch, country ORDER BY active DESC LIMIT 50;

-- What is used and what fails: how often, and in how many reports.
-- What an earlier version of SynckHub counted begins with that version: `v26-12-75.freeze.folder`.
SELECT app, CASE WHEN count.key GLOB 'v[0-9]*' THEN substr(count.key, instr(count.key, '.') + 1) ELSE count.key END AS name,
       sum(count.value) AS times, count(DISTINCT reports.rowid) AS reports
FROM reports, json_each(reports.counts) AS count WHERE day >= date('now', '-30 days')
GROUP BY app, name ORDER BY app, reports DESC;
