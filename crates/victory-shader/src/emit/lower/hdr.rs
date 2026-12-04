//! HDR clamp and NaN/Inf scrubbing (`VICTORY_HDR_CLAMP`, `VICTORY_NAN_GUARD`, `VICTORY_NAN_SCRUB`).

use super::*;

/// Whether pixel float colour outputs are held to the console's HDR range
/// `[-65024, 65024]` (`VICTORY_HDR_CLAMP=0`: off).
pub(super) fn hdr_clamp() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HDR_CLAMP").is_none_or(|v| v != "0"))
}

const HDR_MAX: f32 = 65024.0;
const HALF_MAX_BITS: u32 = 65504.0f32.to_bits();

/// `VICTORY_NAN_SCRUB`: `0` (unset, default off), `1` (scrub pixel color outputs
/// and float / canonical-NaN image stores while preserving `0xFFFFFFFF` masks
/// and infinities), or `2` (scrub all 32-bit `image_store`s as floats).
/// Ported from `MiniVI #402` (`GPL-3.0`).
fn nan_scrub_mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("VICTORY_NAN_SCRUB").ok().as_deref().map(str::trim) {
        Some("1") => 1,
        Some("2") => 2,
        _ => 0,
    })
}

fn nan_scrub_holds_infinity() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_NAN_SCRUB_INF").is_none_or(|v| v != "0"))
}

fn nan_scrub_stores_keep_infinity() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_NAN_SCRUB_STORE_INF").is_none_or(|v| v != "0"))
}

fn nan_exact() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_NAN_EXACT").is_none_or(|v| v != "0"))
}

impl<'a> Lower<'a> {
    /// A float a pixel program exports to a colour target, or a store writes to a typed
    /// image, with NaN made 0 and an infinity made +-65504, so that one bad pixel does not
    /// stay in a history the title blends into every frame (`VICTORY_NAN_GUARD=1`; off until
    /// an A/B on one view shows it helps; part of the translation). `strict` (float targets):
    /// every NaN, so a title that packs an integer into such a target (a -1 sentinel) has it
    /// changed: one reason it is off. Otherwise only the NaNs GPUs make (0x7FC00000 and
    /// 0x7FFFFFFF, either sign) and the infinities: a typed store may
    /// carry an integer's bits, and other NaN patterns are common integers. After
    /// Holds a pixel float colour output to `[-65024, 65024]` (`VICTORY_HDR_CLAMP`).
    /// Prevents >65504 values from becoming `+Inf` in 16-bit float host targets.
    pub(super) fn clamp_hdr(&mut self, f: V) -> V {
        if !hdr_clamp() {
            return f;
        }
        let c = self.cur;
        let min = self.s.m.f32((-HDR_MAX).to_bits());
        let max = self.s.m.f32(HDR_MAX.to_bits());
        let lo = self.binary(35, f, min); // FMax
        let hi = self.binary(36, lo, max); // FMin
        let nan = self.is_nan_f32(f);
        self.s.m.select(c, nan, max, hi)
    }

    /// VIctory-xmem 109cdb56 (lobomfz).
    pub(super) fn nan_guard(&mut self, f: V, strict: bool) -> V {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if !*ON.get_or_init(|| std::env::var_os("VICTORY_NAN_GUARD").is_some_and(|v| v == "1")) {
            return f;
        }
        let c = self.cur;
        let bits = self.as_int(f);
        let mag = self.s.m.i32(0x7FFF_FFFF);
        let abs = self.s.m.bin(c, Bin::And, bits, mag);
        let inf_bits = self.s.m.i32(0x7F80_0000);
        let nan = if strict {
            self.s.m.cmp(c, pred::IUGT, abs, inf_bits)
        } else {
            // 0x7FC00000 is quiet NaN; 0x7FFFFFFF (positive only) is NVIDIA quiet NaN,
            // preserving `0xFFFFFFFF` (-1) integer bitmasks!
            let quiet = self.s.m.i32(0x7FC0_0000);
            let all = self.s.m.i32(0x7FFF_FFFF);
            let a = self.s.m.cmp(c, pred::EQ, abs, quiet);
            let b = self.s.m.cmp(c, pred::EQ, bits, all);
            self.s.m.bin(c, Bin::Or, a, b)
        };
        let inf = self.s.m.cmp(c, pred::EQ, abs, inf_bits);
        let sign_bit = self.s.m.i32(0x8000_0000);
        let sign = self.s.m.bin(c, Bin::And, bits, sign_bit);
        let big = self.s.m.i32(65504f32.to_bits());
        let big = self.s.m.bin(c, Bin::Or, sign, big);
        let zero = self.s.m.i32(0);
        let r = self.s.m.select(c, inf, big, bits);
        let r = self.s.m.select(c, nan, zero, r);
        self.as_float(r)
    }

    pub(super) fn signed_half_max(&mut self, bits: V) -> V {
        let c = self.cur;
        let sign_mask = self.s.m.i32(0x8000_0000);
        let half = self.s.m.i32(HALF_MAX_BITS);
        let sign = self.s.m.bin(c, Bin::And, bits, sign_mask);
        let held = self.s.m.bin(c, Bin::Or, sign, half);
        self.as_float(held)
    }

    pub(super) fn scrub_nan(&mut self, f: V) -> V {
        if nan_scrub_mode() == 0 {
            return f;
        }
        let c = self.cur;
        let zero = self.s.m.f32(0.0f32.to_bits());
        let bits = self.as_int(f);
        let mag_mask = self.s.m.i32(0x7FFF_FFFF);
        let abs_bits = self.s.m.bin(c, Bin::And, bits, mag_mask);
        let inf_bits = self.s.m.i32(0x7F80_0000);
        if !nan_scrub_holds_infinity() {
            let bad = if nan_exact() {
                self.s.m.cmp(c, pred::IUGE, abs_bits, inf_bits)
            } else {
                let a = self.unary(6, f);
                let inf = self.s.m.f32(0x7F80_0000);
                let is_nan = self.s.m.cmp(c, pred::UNO, f, f);
                let is_inf = self.s.m.cmp(c, pred::EQ, a, inf);
                self.s.m.bin(c, Bin::Or, is_nan, is_inf)
            };
            return self.s.m.select(c, bad, zero, f);
        }
        let (is_nan, is_inf) = if nan_exact() {
            (
                self.s.m.cmp(c, pred::IUGT, abs_bits, inf_bits),
                self.s.m.cmp(c, pred::EQ, abs_bits, inf_bits),
            )
        } else {
            let a = self.unary(6, f);
            let inf = self.s.m.f32(0x7F80_0000);
            (
                self.s.m.cmp(c, pred::UNO, f, f),
                self.s.m.cmp(c, pred::EQ, a, inf),
            )
        };
        let held = self.signed_half_max(bits);
        let x = self.s.m.select(c, is_inf, held, f);
        self.s.m.select(c, is_nan, zero, x)
    }

    pub(super) fn scrub_nan_stored(&mut self, f: V) -> V {
        if nan_scrub_mode() == 0 {
            return f;
        }
        if !nan_scrub_stores_keep_infinity() {
            return self.scrub_nan(f);
        }
        let c = self.cur;
        let nan = if nan_exact() {
            self.is_nan_f32(f)
        } else {
            self.s.m.cmp(c, pred::UNO, f, f)
        };
        let zero = self.s.m.f32(0.0f32.to_bits());
        self.s.m.select(c, nan, zero, f)
    }

    pub(super) fn scrub_nan_bits(&mut self, f: V) -> V {
        match nan_scrub_mode() {
            0 => return f,
            2 => return self.scrub_nan_stored(f),
            _ => {}
        }
        let c = self.cur;
        let bits = self.as_int(f);
        let mag_mask = self.s.m.i32(0x7FFF_FFFF);
        let abs_bits = self.s.m.bin(c, Bin::And, bits, mag_mask);
        let quiet = self.s.m.i32(0x7FC0_0000);
        let ones = self.s.m.i32(0x7FFF_FFFF);
        let is_quiet = self.s.m.cmp(c, pred::EQ, abs_bits, quiet);
        let is_ones = self.s.m.cmp(c, pred::EQ, bits, ones);
        let zero = self.s.m.f32(0.0f32.to_bits());
        let nan = self.s.m.bin(c, Bin::Or, is_quiet, is_ones);
        if nan_scrub_stores_keep_infinity() {
            return self.s.m.select(c, nan, zero, f);
        }
        let inf = self.s.m.i32(0x7F80_0000);
        let is_inf = self.s.m.cmp(c, pred::EQ, abs_bits, inf);
        if !nan_scrub_holds_infinity() {
            let bad = self.s.m.bin(c, Bin::Or, is_inf, nan);
            return self.s.m.select(c, bad, zero, f);
        }
        let held = self.signed_half_max(bits);
        let x = self.s.m.select(c, is_inf, held, f);
        self.s.m.select(c, nan, zero, x)
    }

    /// A bit reversal (`code` 30) or a bit count (31) of the 32-bit `a`. On an AMD host one of a
    /// constant is folded here: AMD's compiler (RDNA4) folds a reversal of a constant's bit count
    /// wrongly (`Bfrev(Countbits(K))` as `Bfrev(n) | n`), so it never sees that pattern. Other
    /// hosts emit it as before, so their translations stay. After xcl e5aa419b3 (Diskuss;
    /// GPL-3.0-or-later).
    pub(super) fn bits(&mut self, c: usize, code: u32, a: V) -> V {
        if host_is_amd() && let Some(x) = self.s.m.int_value(a) {
            let x = x as u32;
            return self.s.m.i32(if code == 30 { x.reverse_bits() } else { x.count_ones() });
        }
        let (name, i32t) = (if code == 30 { "unary.i32" } else { "unaryBits.i32" }, self.s.t.i32);
        self.s.op(c, name, Attr::ReadNone, i32t, code, &[a])
    }

    pub(super) fn as_float(&mut self, x: V) -> V {
        self.s.m.cast(self.cur, Cast::Bitcast, x, self.s.t.f32)
    }

    pub(super) fn as_int(&mut self, f: V) -> V {
        self.s.m.cast(self.cur, Cast::Bitcast, f, self.s.t.i32)
    }
}
