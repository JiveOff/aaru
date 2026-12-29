# Aaru's copy

Copied from the folder `crates/auto-artifactarium` of https://github.com/tawan475/irminsul,
revision `2be9ee3ea270f6a0c261b5635033f0d870962dbd`, under its MIT license (see `LICENSE`).
That repository says it gets no more updates.

It is here first for one reason: anyone who can write to a game port, on this computer or on the
local network, can forge messages before the game logs in, and the original spends too much
memory and time on them. The limits are constants of that code, out of reach from outside.

What differs from the original:

| Where | Original | Here |
|---|---|---|
| `oodle.rs`, `MAX_RAW_LEN` | 16 MiB per decompressed message | 2 MiB (real ones: about 200 KB) |
| `lib.rs`, `MAX_RAW_PER_DATAGRAM` | no limit | 16 MiB decompressed per datagram |
| `lib.rs`, `MAX_BRUTEFORCE_ATTEMPTS` | 5 searches per login | 3 |
| `lib.rs`, `MAX_KEY_SEARCH` | no limit | 60 s of key search every 10 min |
| `unk_util.rs`, `MAX_ENCRYPTED_FIELDS` | no limit | 8 fields decrypted per message |
| `kcp.rs`, ACKs with a large timestamp | a warning for each | skipped in silence: they hold no data |
| `kcp.rs`, `Order` and `lib.rs`, `skip_gap` | waits forever for a segment the capture missed | reads on once the other side has acknowledged it for 2 s; `take_late` gives what waited |
| `lib.rs`, `stream_lost` | said in the log only | tells that compressed messages are no longer read |

The command-line program is left out, and `Cargo.toml` stands on its own. `rustfmt.toml` is
the one at the root of the original repository.

The RSA keys in `keys/` are the ones the original publishes: they are not secrets of Aaru.
