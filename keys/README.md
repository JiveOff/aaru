`gi.json` comes from Irminsul (https://github.com/konkers/irminsul, `keys/gi.json`,
commit 0750972a44f443dd209dfd8745cd33b1918dc41f), MIT license: see
`LICENSE-irminsul`. Update it from there after a game patch if `record` reports
"no dispatch key is baked in" right after login.

`release-key.pgp` is the maintainer's public GPG key, the one that signs published versions of
Aaru: fingerprint 5618 D814 2A9C 85A8 9BE0 072B 2AE3 B4CF A240 6B91. Only the key itself
was kept from https://github.com/JiveOff.gpg, without the name and address. An installed
Aaru refuses any update that this key has not signed: see `docs/releases.md`.
