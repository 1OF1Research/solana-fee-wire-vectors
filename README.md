# solana-fee-wire-vectors

Offline, dependency-free Rust vectors for Solana legacy and v0 transaction fees and compact-u16 (shortvec) wire lengths, derived from public documentation read 2026-12-14.

    cargo test --offline

15 tests (12 crate tests plus 3 independent tests over 2,500 oracle rows and exhaustive compact-u16 strings): base fee and its split, ceiling prioritization fee boundaries, default compute limits with the transaction cap, oversized-limit cost, stated-limit clamping, named refusals, upstream solana-short-vec vectors, every value round-tripped at shortest length, strict refusals, and stream reading.

A fee past u64 is refused here, where runtime code seen in public results saturates; no Agave or Firedancer parity run. Limits: v1 absolute fees out of scope; callers classify builtin instructions; no keys, signing, network, rent, or live quote. MIT.
