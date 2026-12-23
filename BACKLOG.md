# Backlog

One line per open item: `- [ ] <binary sentence>`; a closed item becomes `- [x]`.

- [ ] The module `switchboard sync --then-node <script>` runs is ported to Rust, so a sync starts no Node process at all (today it spawns `node -e` to call the module's `main([])`, ~37 MB for that child).
- [ ] `switchboard sync` is proven on Linux and macOS by a real run (the Linux binary is built; only Windows ran the differential).
- [ ] A skill copied by the sync whose source command file disappeared is removed by the sync, without touching skills other tools installed there (inherited from the Node script, which never removes one).
- [x] The shared gates are green on this repository (2026-12-23: 115 findings, now 0): public texts in English, invented paths and texts of the Node script declared in `.assay-gates`, and the hook line above any `exec`, where the shell reaches it.
