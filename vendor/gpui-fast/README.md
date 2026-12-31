# GPUI Fast placeholder

Our apps run on the official GPUI and never compile GPUI Fast. Cargo still
resolves it, because GPUI Kit names it in optional features, and version
0.1.24 requires ICU 2.4. PdfCraft's JavaScript engine (`boa_engine` 0.22)
requires ICU 2.3, and so does Folio's text layout (`parley` 0.13), so they cannot
share a lockfile with it.

This empty crate takes GPUI Fast's place in `[patch.crates-io]`. Compiling it
is an error.

Delete it when `boa_engine` and `parley` accept ICU 2.4, or when GPUI Kit stops pulling
GPUI Fast into the lockfile. A GPUI Kit upgrade that needs a newer GPUI Fast
must raise the version here.
