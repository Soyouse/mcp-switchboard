# Backlog

One line per open item: `- [ ] <binary sentence>`; a closed item becomes `- [x]`.

- [ ] The module `switchboard sync --then-node <script>` runs is ported to Rust, so a sync starts no Node process at all (today it spawns `node -e` to call the module's `main([])`, ~37 MB for that child).
- [ ] `switchboard sync` is proven on Linux and macOS by a real run (the Linux binary is built; only Windows ran the differential).
- [ ] A skill copied by the sync whose source command file disappeared is removed by the sync, without touching skills other tools installed there (inherited from the Node script, which never removes one).
