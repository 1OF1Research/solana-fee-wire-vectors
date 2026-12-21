//! Offline Solana legacy / v0 transaction fee and compact-u16 vectors.
//!
//! Derived 2026-12-14 from public documentation only:
//! - Solana developer docs, Fees: 5,000 lamports per signature, half of the
//!   base fee burned and half to the validator; prioritization fee
//!   `ceil(compute_unit_price * compute_unit_limit / 1,000,000)` lamports,
//!   all to the validator; default 200,000 compute units per instruction,
//!   3,000 for a builtin instruction, 1,400,000 maximum per transaction.
//!   The v1 format sets an absolute lamport total instead, so v1 is out of
//!   scope here and is never priced by this crate.
//! - Public compact-u16 (shortvec) layout: seven value bits per byte, low
//!   group first, high bit means another byte follows, one to three bytes,
//!   shortest form only.
//!
//! No keys, no signing, no network, no validator binary. A fee from this
//! crate is arithmetic over stated inputs, not a quote from a live cluster.

pub const LAMPORTS_PER_SIGNATURE: u64 = 5_000;
pub const DEFAULT_INSTRUCTION_CU: u64 = 200_000;
pub const BUILTIN_INSTRUCTION_CU: u64 = 3_000;
pub const MAX_TRANSACTION_CU: u64 = 1_400_000;
pub const MICRO_LAMPORTS_PER_LAMPORT: u128 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    NoSignatures,
    Overflow,
    Truncated,
    OverlongCompactU16,
    CompactU16TooLong,
    CompactU16Overflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fee {
    pub base_lamports: u64,
    pub burned_lamports: u64,
    pub prioritization_lamports: u64,
    pub validator_lamports: u64,
    pub total_lamports: u64,
}

/// Effective limit for a stated `SetComputeUnitLimit` value. The public
/// compute-budget page (read 2026-12-14) says any u32 is accepted and the
/// effective limit is clamped to 1,400,000, so an oversized stated limit
/// is clamped here, never refused.
pub fn effective_cu_limit(stated: u64) -> u64 { stated.min(MAX_TRANSACTION_CU) }

/// Prioritization fee for a stated price (micro-lamports per compute unit)
/// and a stated limit, priced on the effective (clamped) limit. Charged
/// on the limit, so this function takes no "units used" input on purpose.
/// Sensitivity: a fee past u64 is refused as Overflow here; runtime code
/// read in public search results saturates instead, so that extreme is a
/// named difference, not a claimed match.
pub fn prioritization_fee(price_micro_lamports: u64, cu_limit: u64) -> Result<u64, Error> {
    let product = price_micro_lamports as u128 * effective_cu_limit(cu_limit) as u128;
    let lamports = product.div_ceil(MICRO_LAMPORTS_PER_LAMPORT);
    u64::try_from(lamports).map_err(|_| Error::Overflow)
}

/// Whole legacy / v0 fee, with the base-fee split kept visible.
/// 5,000 is even, so the half-and-half split has no rounding case.
pub fn transaction_fee(signatures: u64, price_micro_lamports: u64, cu_limit: u64) -> Result<Fee, Error> {
    if signatures == 0 {
        return Err(Error::NoSignatures);
    }
    let base = signatures.checked_mul(LAMPORTS_PER_SIGNATURE).ok_or(Error::Overflow)?;
    let priority = prioritization_fee(price_micro_lamports, cu_limit)?;
    let burned = base / 2;
    let validator = (base - burned).checked_add(priority).ok_or(Error::Overflow)?;
    let total = base.checked_add(priority).ok_or(Error::Overflow)?;
    Ok(Fee { base_lamports: base, burned_lamports: burned, prioritization_lamports: priority, validator_lamports: validator, total_lamports: total })
}

/// Default requested limit from instruction counts, capped at the
/// transaction maximum. Sensitivity: callers must classify instructions;
/// this crate does not decide which programs are builtin, and a stated
/// compute-budget limit in a real transaction replaces this default.
pub fn default_cu_limit(ordinary_instructions: u64, builtin_instructions: u64) -> u64 {
    let sum = ordinary_instructions as u128 * DEFAULT_INSTRUCTION_CU as u128
        + builtin_instructions as u128 * BUILTIN_INSTRUCTION_CU as u128;
    sum.min(MAX_TRANSACTION_CU as u128) as u64
}

/// Overpayment, in lamports, from requesting `requested` units when
/// `needed` would have done, at one price. Both limits are checked.
pub fn oversized_limit_cost(price_micro_lamports: u64, requested: u64, needed: u64) -> Result<u64, Error> {
    let a = prioritization_fee(price_micro_lamports, requested)?;
    let b = prioritization_fee(price_micro_lamports, needed)?;
    Ok(a.saturating_sub(b))
}

pub fn encode_compact_u16(value: u16) -> Vec<u8> {
    let mut rest = value as u32;
    let mut out = Vec::new();
    loop {
        let low = (rest & 0x7f) as u8;
        rest >>= 7;
        if rest == 0 {
            out.push(low);
            return out;
        }
        out.push(low | 0x80);
    }
}

/// Strict decoder. Returns the value and bytes read. Refuses truncation,
/// a fourth byte, continuation on the third byte, bits above bit 15, and
/// overlong forms whose final seven-bit group is zero.
pub fn decode_compact_u16(bytes: &[u8]) -> Result<(u16, usize), Error> {
    let mut value: u32 = 0;
    for i in 0..3 {
        let byte = *bytes.get(i).ok_or(Error::Truncated)?;
        let group = (byte & 0x7f) as u32;
        let continues = byte & 0x80 != 0;
        if i == 2 {
            if continues {
                return Err(Error::CompactU16TooLong);
            }
            if group > 0x03 {
                return Err(Error::CompactU16Overflow);
            }
        }
        value |= group << (7 * i);
        if !continues {
            if i > 0 && group == 0 {
                return Err(Error::OverlongCompactU16);
            }
            return Ok((value as u16, i + 1));
        }
    }
    Err(Error::CompactU16TooLong)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_fee_and_split() {
        let f = transaction_fee(1, 0, 200_000).unwrap();
        assert_eq!((f.base_lamports, f.burned_lamports, f.validator_lamports, f.total_lamports), (5_000, 2_500, 2_500, 5_000));
        let f = transaction_fee(3, 0, 0).unwrap();
        assert_eq!((f.base_lamports, f.burned_lamports), (15_000, 7_500));
    }

    #[test]
    fn priority_fee_published_shape() {
        // 200,000 units at 100,000 micro-lamports = 20,000 lamports.
        assert_eq!(prioritization_fee(100_000, 200_000), Ok(20_000));
        assert_eq!(transaction_fee(1, 100_000, 200_000).unwrap().total_lamports, 25_000);
        assert_eq!(transaction_fee(1, 100_000, 200_000).unwrap().validator_lamports, 22_500);
    }

    #[test]
    fn ceiling_boundaries() {
        assert_eq!(prioritization_fee(0, 1_400_000), Ok(0));
        assert_eq!(prioritization_fee(1, 1), Ok(1));          // rounds up
        assert_eq!(prioritization_fee(1, 50_000), Ok(1));     // rounds up
        assert_eq!(prioritization_fee(5, 200_000), Ok(1));    // exact 1,000,000
        assert_eq!(prioritization_fee(5, 200_001), Ok(2));    // one unit past
        assert_eq!(prioritization_fee(1_000_000, 1_400_000), Ok(1_400_000));
    }

    #[test]
    fn refusals_are_named() {
        assert_eq!(transaction_fee(0, 0, 0), Err(Error::NoSignatures));
        assert_eq!(prioritization_fee(u64::MAX, 1_400_000), Err(Error::Overflow));
        assert_eq!(transaction_fee(u64::MAX, 0, 0), Err(Error::Overflow));
    }

    #[test]
    fn default_limits_and_cap() {
        assert_eq!(default_cu_limit(1, 0), 200_000);
        assert_eq!(default_cu_limit(0, 1), 3_000);
        assert_eq!(default_cu_limit(2, 2), 406_000);
        assert_eq!(default_cu_limit(7, 0), 1_400_000);
        assert_eq!(default_cu_limit(8, 0), 1_400_000);
        assert_eq!(default_cu_limit(u64::MAX, u64::MAX), 1_400_000);
        assert_eq!(default_cu_limit(0, 0), 0);
    }

    #[test]
    fn oversized_limit_has_a_price() {
        // Default 200,000 requested, 50,000 needed, 10,000 micro-lamports.
        assert_eq!(oversized_limit_cost(10_000, 200_000, 50_000), Ok(1_500));
        assert_eq!(oversized_limit_cost(10_000, 50_000, 200_000), Ok(0));
        // Oversized stated limits clamp to the maximum, so they price alike.
        assert_eq!(oversized_limit_cost(10_000, 1_400_001, 0), oversized_limit_cost(10_000, 1_400_000, 0));
    }

    #[test]
    fn compact_u16_vectors() {
        let cases: &[(u16, &[u8])] = &[
            (0, &[0x00]), (1, &[0x01]), (127, &[0x7f]),
            (128, &[0x80, 0x01]), (300, &[0xac, 0x02]),
            (16_383, &[0xff, 0x7f]), (16_384, &[0x80, 0x80, 0x01]),
            (65_535, &[0xff, 0xff, 0x03]),
        ];
        for (v, bytes) in cases {
            assert_eq!(encode_compact_u16(*v), *bytes, "encode {v}");
            assert_eq!(decode_compact_u16(bytes), Ok((*v, bytes.len())), "decode {v}");
        }
    }

    #[test]
    fn compact_u16_every_value_round_trips() {
        for v in 0..=u16::MAX {
            let bytes = encode_compact_u16(v);
            let want_len = if v < 128 { 1 } else if v < 16_384 { 2 } else { 3 };
            assert_eq!(bytes.len(), want_len);
            assert_eq!(decode_compact_u16(&bytes), Ok((v, want_len)));
        }
    }

    #[test]
    fn compact_u16_strict_refusals() {
        assert_eq!(decode_compact_u16(&[]), Err(Error::Truncated));
        assert_eq!(decode_compact_u16(&[0x80]), Err(Error::Truncated));
        assert_eq!(decode_compact_u16(&[0x85, 0x00]), Err(Error::OverlongCompactU16)); // 5 in two bytes
        assert_eq!(decode_compact_u16(&[0x80, 0x80, 0x00]), Err(Error::OverlongCompactU16));
        assert_eq!(decode_compact_u16(&[0xff, 0xff, 0x04]), Err(Error::CompactU16Overflow));
        assert_eq!(decode_compact_u16(&[0x80, 0x80, 0x81, 0x01]), Err(Error::CompactU16TooLong));
    }

    #[test]
    fn stated_limit_clamps_like_the_public_page() {
        assert_eq!(effective_cu_limit(1_400_001), 1_400_000);
        assert_eq!(effective_cu_limit(u32::MAX as u64), 1_400_000);
        assert_eq!(prioritization_fee(10_000, u32::MAX as u64), prioritization_fee(10_000, 1_400_000));
    }

    #[test]
    fn upstream_short_vec_vectors() {
        // solana-short-vec public source tests, read on docs.rs 2026-12-14:
        // every good and bad byte string in test_deserialize / encode_len.
        let good: &[(u16, &[u8])] = &[(0,&[0]),(0x7f,&[0x7f]),(0x80,&[0x80,1]),(0xff,&[0xff,1]),
            (0x100,&[0x80,2]),(0x7ff,&[0xff,0x0f]),(0x3fff,&[0xff,0x7f]),(0x4000,&[0x80,0x80,1]),
            (0x7fff,&[0xff,0xff,1]),(0xffff,&[0xff,0xff,3])];
        for (v,b) in good { assert_eq!(encode_compact_u16(*v),*b); assert_eq!(decode_compact_u16(b),Ok((*v,b.len()))); }
        let bad: &[&[u8]] = &[&[0x80,0],&[0x80,0x80,0],&[0xff,0],&[0xff,0x80,0],&[0x80,0x81,0],
            &[0xff,0x81,0],&[0x80,0x82,0],&[0xff,0x8f,0],&[0xff,0xff,0],&[],&[0x80],
            &[0x80,0x80,0x80,0],&[0x80,0x80,4],&[0x80,0x80,6],&[0x81,0x80,0]];
        for b in bad { assert!(decode_compact_u16(b).is_err(), "{b:02x?}"); }
    }

    #[test]
    fn decoder_reports_bytes_read_for_a_stream() {
        let mut stream = encode_compact_u16(300);
        stream.extend(encode_compact_u16(2));
        let (a, n) = decode_compact_u16(&stream).unwrap();
        assert_eq!(a, 300);
        assert_eq!(decode_compact_u16(&stream[n..]), Ok((2, 1)));
    }
}
