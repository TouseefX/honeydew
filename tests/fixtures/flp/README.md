# Real FL Studio fixtures

These are real FL Studio project files used for byte-level FLP reader/writer regression tests:

- `FL-20.8.4.flp`: FL Studio 20.8.4.2576, legacy event framing and 32-byte playlist records.
- `FL-25.2.5-features.flp`: FL Studio 25.2.5.5055, extended event IDs, event-169 flags, and 80-byte playlist records.

Source: the unmodified files from the PyFLP community fork's fixture corpus,
https://github.com/ByteBakehouseInc/PyFLP/tree/b171ceee5a05c65b98b673b4dd1e124b97f41b7a/tests/assets .
PyFLP is Copyright (C) 2022 demberto and contributors, licensed GPL-3.0-or-later; see the
upstream `LICENSE` and the repository's `LICENSE`.

A successful parse or byte-identical serialization here is not a native FL Studio load or round-trip test.
