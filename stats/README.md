# Statistics

The apps send one report on each day they are used, unless this is switched off in Settings,
where a person also sees exactly what is sent. This folder is what receives it: a small Cloudflare
Worker (`worker.js`) and one table (`schema.sql`) in a database in the European Union.

A report has no name, file name or text. It says which app and version, on which system, whether
it is the first report of that copy ever, this week or this month, and how often each thing was used
or failed. Folio and SynckHub PDF add `computer`, a random number they share on one computer, so that
both apps on it count once and a report that arrives twice is kept once. SynckHub never sends it. `worker.test.mjs` shows one. We add the day and the country of the connection. The address
is used for a moment to slow down floods, and is neither stored nor logged. Reports from SynckHub also
name the Hub.

`report.sql` reads what came in. From this folder:

    wrangler d1 execute synckhub-stats --remote --file schema.sql   # once
    wrangler deploy
    wrangler d1 execute synckhub-stats --remote --command="$(cat report.sql)"
