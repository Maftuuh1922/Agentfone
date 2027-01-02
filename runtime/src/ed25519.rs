//! Ed25519 signature check for the release manifest. Verification only.
use crate::sha256::sha512;

const L: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10,
];

pub fn verify(public: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let Some(a) = Point::decompress(public) else {
        return false;
    };
    let Some(r) = Point::decompress(signature[..32].try_into().unwrap()) else {
        return false;
    };
    let mut s = [0u8; 32];
    s.copy_from_slice(&signature[32..]);
    if !below_l(&s) {
        return false;
    }
    let mut hash_input = Vec::with_capacity(64 + message.len());
    hash_input.extend_from_slice(&signature[..32]);
    hash_input.extend_from_slice(public);
    hash_input.extend_from_slice(message);
    let h = reduce(&sha512(&hash_input));
    // [S]B == R + [h]A
    let sb = Point::base().mul(&s);
    let ha = a.mul(&h);
    let rhs = r.add(ha);
    sb.equal(rhs)
}

fn below_l(s: &[u8; 32]) -> bool {
    for i in (0..32).rev() {
        if s[i] < L[i] {
            return true;
        }
        if s[i] > L[i] {
            return false;
        }
    }
    false
}

fn reduce(hash: &[u8; 64]) -> [u8; 32] {
    // Shift the 512-bit little-endian hash into a remainder modulo L.
    let mut rem = [0u8; 33];
    for bit in (0..512).rev() {
        let mut carry = 0u8;
        for byte in rem.iter_mut() {
            let next = *byte >> 7;
            *byte = (*byte << 1) | carry;
            carry = next;
        }
        if (hash[bit / 8] >> (bit % 8)) & 1 == 1 {
            rem[0] |= 1;
        }
        if ge_l(&rem) {
            sub_l(&mut rem);
        }
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&rem[..32]);
    out
}

fn ge_l(rem: &[u8; 33]) -> bool {
    if rem[32] != 0 {
        return true;
    }
    for i in (0..32).rev() {
        if rem[i] > L[i] {
            return true;
        }
        if rem[i] < L[i] {
            return false;
        }
    }
    true
}

fn sub_l(rem: &mut [u8; 33]) {
    let mut borrow = 0i16;
    for i in 0..32 {
        let v = rem[i] as i16 - L[i] as i16 - borrow;
        if v < 0 {
            rem[i] = (v + 256) as u8;
            borrow = 1;
        } else {
            rem[i] = v as u8;
            borrow = 0;
        }
    }
    rem[32] = (rem[32] as i16 - borrow) as u8;
}

#[derive(Clone, Copy)]
struct Fe([i64; 10]);

impl Fe {
    fn zero() -> Self {
        Self([0; 10])
    }
    fn one() -> Self {
        let mut f = Self::zero();
        f.0[0] = 1;
        f
    }
    fn from_bytes(bytes: &[u8; 32]) -> Self {
        let load = |i: usize| -> i64 {
            let mut b = [0u8; 8];
            let n = (32 - i).min(8);
            b[..n].copy_from_slice(&bytes[i..i + n]);
            i64::from_le_bytes(b)
        };
        let mut h = [0i64; 10];
        h[0] = load(0) & 0x3ffffff;
        h[1] = (load(3) >> 2) & 0x1ffffff;
        h[2] = (load(6) >> 3) & 0x3ffffff;
        h[3] = (load(9) >> 5) & 0x1ffffff;
        h[4] = (load(12) >> 6) & 0x3ffffff;
        h[5] = load(16) & 0x1ffffff;
        h[6] = (load(19) >> 1) & 0x3ffffff;
        h[7] = (load(22) >> 3) & 0x1ffffff;
        h[8] = (load(25) >> 4) & 0x3ffffff;
        h[9] = (load(28) >> 6) & 0x1ffffff;
        Self(h)
    }
    fn to_bytes(self) -> [u8; 32] {
        let mut h = self.carry().0;
        let mut q = (19 * h[9] + (1 << 24)) >> 25;
        for i in 0..5 {
            q = (h[2 * i] + q) >> 26;
            q = (h[2 * i + 1] + q) >> 25;
        }
        h[0] += 19 * q;
        let mut carry = 0i64;
        for (i, limb) in h.iter_mut().enumerate() {
            *limb += carry;
            let bits = if i % 2 == 0 { 26 } else { 25 };
            carry = *limb >> bits;
            *limb -= carry << bits;
        }
        let mut s = [0u8; 32];
        s[0] = h[0] as u8;
        s[1] = (h[0] >> 8) as u8;
        s[2] = (h[0] >> 16) as u8;
        s[3] = ((h[0] >> 24) | (h[1] << 2)) as u8;
        s[4] = (h[1] >> 6) as u8;
        s[5] = (h[1] >> 14) as u8;
        s[6] = ((h[1] >> 22) | (h[2] << 3)) as u8;
        s[7] = (h[2] >> 5) as u8;
        s[8] = (h[2] >> 13) as u8;
        s[9] = ((h[2] >> 21) | (h[3] << 5)) as u8;
        s[10] = (h[3] >> 3) as u8;
        s[11] = (h[3] >> 11) as u8;
        s[12] = ((h[3] >> 19) | (h[4] << 6)) as u8;
        s[13] = (h[4] >> 2) as u8;
        s[14] = (h[4] >> 10) as u8;
        s[15] = (h[4] >> 18) as u8;
        s[16] = h[5] as u8;
        s[17] = (h[5] >> 8) as u8;
        s[18] = (h[5] >> 16) as u8;
        s[19] = ((h[5] >> 24) | (h[6] << 1)) as u8;
        s[20] = (h[6] >> 7) as u8;
        s[21] = (h[6] >> 15) as u8;
        s[22] = ((h[6] >> 23) | (h[7] << 3)) as u8;
        s[23] = (h[7] >> 5) as u8;
        s[24] = (h[7] >> 13) as u8;
        s[25] = ((h[7] >> 21) | (h[8] << 4)) as u8;
        s[26] = (h[8] >> 4) as u8;
        s[27] = (h[8] >> 12) as u8;
        s[28] = ((h[8] >> 20) | (h[9] << 6)) as u8;
        s[29] = (h[9] >> 2) as u8;
        s[30] = (h[9] >> 10) as u8;
        s[31] = (h[9] >> 18) as u8;
        s
    }
    fn carry(self) -> Self {
        let mut h = self.0;
        for _ in 0..2 {
            for i in 0..10 {
                let bits = if i % 2 == 0 { 26 } else { 25 };
                let c = h[i] >> bits;
                h[i] -= c << bits;
                if i == 9 {
                    h[0] += c * 19;
                } else {
                    h[i + 1] += c;
                }
            }
        }
        Self(h)
    }
    fn add(self, other: Self) -> Self {
        let mut h = [0i64; 10];
        for i in 0..10 {
            h[i] = self.0[i] + other.0[i];
        }
        Self(h).carry()
    }
    fn sub(self, other: Self) -> Self {
        let mut h = [0i64; 10];
        for i in 0..10 {
            h[i] = self.0[i] - other.0[i];
        }
        Self(h).carry()
    }
    fn neg(self) -> Self {
        Self::zero().sub(self)
    }
    fn mul(self, other: Self) -> Self {
        let a = self.0;
        let b = other.0;
        let b1_19 = 19 * b[1];
        let b2_19 = 19 * b[2];
        let b3_19 = 19 * b[3];
        let b4_19 = 19 * b[4];
        let b5_19 = 19 * b[5];
        let b6_19 = 19 * b[6];
        let b7_19 = 19 * b[7];
        let b8_19 = 19 * b[8];
        let b9_19 = 19 * b[9];
        let a1_2 = 2 * a[1];
        let a3_2 = 2 * a[3];
        let a5_2 = 2 * a[5];
        let a7_2 = 2 * a[7];
        let a9_2 = 2 * a[9];
        let mut h = [0i128; 10];
        h[0] = (a[0] * b[0]
            + a1_2 * b9_19
            + a[2] * b8_19
            + a3_2 * b7_19
            + a[4] * b6_19
            + a5_2 * b5_19
            + a[6] * b4_19
            + a7_2 * b3_19
            + a[8] * b2_19
            + a9_2 * b1_19) as i128;
        h[1] = (a[0] * b[1]
            + a[1] * b[0]
            + a[2] * b9_19
            + a[3] * b8_19
            + a[4] * b7_19
            + a[5] * b6_19
            + a[6] * b5_19
            + a[7] * b4_19
            + a[8] * b3_19
            + a[9] * b2_19) as i128;
        h[2] = (a[0] * b[2]
            + a1_2 * b[1]
            + a[2] * b[0]
            + a3_2 * b9_19
            + a[4] * b8_19
            + a5_2 * b7_19
            + a[6] * b6_19
            + a7_2 * b5_19
            + a[8] * b4_19
            + a9_2 * b3_19) as i128;
        h[3] = (a[0] * b[3]
            + a[1] * b[2]
            + a[2] * b[1]
            + a[3] * b[0]
            + a[4] * b9_19
            + a[5] * b8_19
            + a[6] * b7_19
            + a[7] * b6_19
            + a[8] * b5_19
            + a[9] * b4_19) as i128;
        h[4] = (a[0] * b[4]
            + a1_2 * b[3]
            + a[2] * b[2]
            + a3_2 * b[1]
            + a[4] * b[0]
            + a5_2 * b9_19
            + a[6] * b8_19
            + a7_2 * b7_19
            + a[8] * b6_19
            + a9_2 * b5_19) as i128;
        h[5] = (a[0] * b[5]
            + a[1] * b[4]
            + a[2] * b[3]
            + a[3] * b[2]
            + a[4] * b[1]
            + a[5] * b[0]
            + a[6] * b9_19
            + a[7] * b8_19
            + a[8] * b7_19
            + a[9] * b6_19) as i128;
        h[6] = (a[0] * b[6]
            + a1_2 * b[5]
            + a[2] * b[4]
            + a3_2 * b[3]
            + a[4] * b[2]
            + a5_2 * b[1]
            + a[6] * b[0]
            + a7_2 * b9_19
            + a[8] * b8_19
            + a9_2 * b7_19) as i128;
        h[7] = (a[0] * b[7]
            + a[1] * b[6]
            + a[2] * b[5]
            + a[3] * b[4]
            + a[4] * b[3]
            + a[5] * b[2]
            + a[6] * b[1]
            + a[7] * b[0]
            + a[8] * b9_19
            + a[9] * b8_19) as i128;
        h[8] = (a[0] * b[8]
            + a1_2 * b[7]
            + a[2] * b[6]
            + a3_2 * b[5]
            + a[4] * b[4]
            + a5_2 * b[3]
            + a[6] * b[2]
            + a7_2 * b[1]
            + a[8] * b[0]
            + a9_2 * b9_19) as i128;
        h[9] = (a[0] * b[9]
            + a[1] * b[8]
            + a[2] * b[7]
            + a[3] * b[6]
            + a[4] * b[5]
            + a[5] * b[4]
            + a[6] * b[3]
            + a[7] * b[2]
            + a[8] * b[1]
            + a[9] * b[0]) as i128;
        let mut out = [0i64; 10];
        let mut carry = 0i128;
        for i in 0..10 {
            let bits = if i % 2 == 0 { 26 } else { 25 };
            let v = h[i] + carry;
            out[i] = (v & ((1 << bits) - 1)) as i64;
            carry = v >> bits;
        }
        out[0] += (carry as i64) * 19;
        Self(out).carry()
    }
    fn sq(self) -> Self {
        self.mul(self)
    }
    fn pow_p58(self) -> Self {
        // z^((p-5)/8) used by square-root recovery.
        let z = self;
        let z2 = z.sq();
        let z9 = z2.sq().sq().mul(z);
        let z11 = z9.mul(z2);
        let z2_5_0 = z11.sq().mul(z9);
        let mut t = z2_5_0;
        for _ in 0..5 {
            t = t.sq();
        }
        let z2_10_0 = t.mul(z2_5_0);
        t = z2_10_0;
        for _ in 0..10 {
            t = t.sq();
        }
        let z2_20_0 = t.mul(z2_10_0);
        t = z2_20_0;
        for _ in 0..20 {
            t = t.sq();
        }
        let z2_40_0 = t.mul(z2_20_0);
        t = z2_40_0;
        for _ in 0..10 {
            t = t.sq();
        }
        let z2_50_0 = t.mul(z2_10_0);
        t = z2_50_0;
        for _ in 0..50 {
            t = t.sq();
        }
        let z2_100_0 = t.mul(z2_50_0);
        t = z2_100_0;
        for _ in 0..100 {
            t = t.sq();
        }
        let z2_200_0 = t.mul(z2_100_0);
        t = z2_200_0;
        for _ in 0..50 {
            t = t.sq();
        }
        let z2_250_0 = t.mul(z2_50_0);
        t = z2_250_0;
        for _ in 0..2 {
            t = t.sq();
        }
        t.mul(z)
    }
    fn is_zero(self) -> bool {
        self.to_bytes() == [0; 32]
    }
    fn is_negative(self) -> bool {
        self.to_bytes()[0] & 1 == 1
    }
}

// d = -121665/121666
fn d() -> Fe {
    Fe::from_bytes(&[
        0xa3, 0x78, 0x59, 0x13, 0xca, 0x4d, 0xeb, 0x75, 0xab, 0xd8, 0x41, 0x41, 0x4d, 0x0a, 0x70,
        0x00, 0x98, 0xe8, 0x79, 0x77, 0x79, 0x40, 0xc7, 0x8c, 0x73, 0xfe, 0x6f, 0x2b, 0xee, 0x6c,
        0x03, 0x52,
    ])
}
fn d2() -> Fe {
    d().add(d())
}
fn sqrt_m1() -> Fe {
    Fe::from_bytes(&[
        0xb0, 0xa0, 0x0e, 0x4a, 0x27, 0x1b, 0xee, 0xc4, 0x78, 0xe4, 0x2f, 0xad, 0x06, 0x18, 0x43,
        0x2f, 0xa7, 0xd7, 0xfb, 0x3d, 0x99, 0x00, 0x4d, 0x2b, 0x0b, 0xdf, 0xc1, 0x4f, 0x80, 0x24,
        0x83, 0x2b,
    ])
}

#[derive(Clone, Copy)]
struct Point {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

impl Point {
    fn identity() -> Self {
        Self {
            x: Fe::zero(),
            y: Fe::one(),
            z: Fe::one(),
            t: Fe::zero(),
        }
    }
    fn base() -> Self {
        // y = 4/5
        let y = Fe::from_bytes(&[
            0x58, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66,
            0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66,
            0x66, 0x66, 0x66, 0x66,
        ]);
        let x = Fe::from_bytes(&[
            0x1a, 0xd5, 0x25, 0x8f, 0x60, 0x2d, 0x56, 0xc9, 0xb2, 0xa7, 0x25, 0x95, 0x60, 0xc7,
            0x2c, 0x69, 0x5c, 0xdc, 0xd6, 0xfd, 0x31, 0xe2, 0xa4, 0xc0, 0xfe, 0x53, 0x6e, 0xcd,
            0xd3, 0x36, 0x69, 0x21,
        ]);
        Self {
            x,
            y,
            z: Fe::one(),
            t: x.mul(y),
        }
    }
    fn decompress(bytes: &[u8; 32]) -> Option<Self> {
        let mut y_bytes = *bytes;
        let sign = y_bytes[31] >> 7;
        y_bytes[31] &= 0x7f;
        let y = Fe::from_bytes(&y_bytes);
        let y2 = y.sq();
        let u = y2.sub(Fe::one());
        let v = d().mul(y2).add(Fe::one());
        let v3 = v.sq().mul(v);
        let v7 = v3.sq().mul(v);
        let mut x = u.mul(v3).mul(u.mul(v7).pow_p58());
        let vx2 = v.mul(x.sq());
        if vx2.sub(u).is_zero() {
            // ok
        } else if vx2.add(u).is_zero() {
            x = x.mul(sqrt_m1());
        } else {
            return None;
        }
        if x.is_negative() != (sign == 1) {
            x = x.neg();
        }
        if x.is_zero() && sign == 1 {
            return None;
        }
        Some(Self {
            x,
            y,
            z: Fe::one(),
            t: x.mul(y),
        })
    }
    fn add(self, other: Self) -> Self {
        let a = self.y.sub(self.x).mul(other.y.sub(other.x));
        let b = self.y.add(self.x).mul(other.y.add(other.x));
        let c = self.t.mul(d2()).mul(other.t);
        let d = self.z.mul(other.z).add(self.z.mul(other.z));
        let e = b.sub(a);
        let f = d.sub(c);
        let g = d.add(c);
        let h = b.add(a);
        Self {
            x: e.mul(f),
            y: g.mul(h),
            z: f.mul(g),
            t: e.mul(h),
        }
    }
    fn double(self) -> Self {
        self.add(self)
    }
    fn mul(self, scalar: &[u8; 32]) -> Self {
        let mut acc = Self::identity();
        for i in (0..256).rev() {
            acc = acc.double();
            if (scalar[i / 8] >> (i % 8)) & 1 == 1 {
                acc = acc.add(self);
            }
        }
        acc
    }
    fn equal(self, other: Self) -> bool {
        let x1 = self.x.mul(other.z);
        let x2 = other.x.mul(self.z);
        let y1 = self.y.mul(other.z);
        let y2 = other.y.mul(self.z);
        x1.sub(x2).is_zero() && y1.sub(y2).is_zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256::parse_hex;

    #[test]
    fn rfc8032_empty_message() {
        let public: [u8; 32] =
            parse_hex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
                .unwrap()
                .try_into()
                .unwrap();
        let signature: [u8; 64] = parse_hex(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
        )
        .unwrap()
        .try_into()
        .unwrap();
        assert!(verify(&public, b"", &signature));
        assert!(!verify(&public, b"x", &signature));
    }
}
