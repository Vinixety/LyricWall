//! Updates: once a day LyricWall reads a small text file on its GitHub page. If that
//! names a newer version, it downloads it, checks it, and puts it in its own place.

/// What `update/latest.txt` on the GitHub page says.
#[derive(Clone, Debug, PartialEq)]
pub struct Latest {
    pub version: [u32; 3],
    pub size: usize,
    pub sha256: [u8; 32],
}

/// Files bigger than this are certainly not LyricWall.
pub const LARGEST: usize = 40 << 20;

pub fn version(s: &str) -> Option<[u32; 3]> {
    let v: Vec<u32> = s.trim().split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}

pub fn mine() -> [u32; 3] {
    version(env!("CARGO_PKG_VERSION")).unwrap()
}

pub fn parse(text: &str) -> Option<Latest> {
    let get = |k: &str| text.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=')).map(str::trim);
    let hex = get("sha256")?;
    if hex.len() != 64 || !hex.is_ascii() {
        return None;
    }
    let mut sha256 = [0; 32];
    for (i, b) in sha256.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    let size = get("size")?.parse().ok()?;
    (100_000..=LARGEST).contains(&size).then_some(Latest { version: version(get("version")?)?, size, sha256 })
}

/// Is this download really the announced file?
pub fn genuine(l: &Latest, file: &[u8]) -> bool {
    file.len() == l.size && file.starts_with(b"MZ") && sha256(file) == l.sha256
}

/// The checksum that GitHub, Windows and everybody else uses (FIPS 180-4).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let hash = Hash::new();
    let mut h = hash.start;
    let mut tail = data[data.len() / 64 * 64..].to_vec();
    tail.push(0x80);
    while tail.len() % 64 != 56 {
        tail.push(0);
    }
    tail.extend((data.len() as u64 * 8).to_be_bytes());
    for block in data.chunks_exact(64).chain(tail.chunks_exact(64)) {
        hash.block(&mut h, block.try_into().unwrap());
    }
    let mut out = [0; 32];
    h.iter().enumerate().for_each(|(i, x)| out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes()));
    out
}

pub type State = [u32; 8];

pub struct Hash {
    pub start: State,
    k: [u32; 64],
}

impl Default for Hash {
    fn default() -> Self {
        Hash::new()
    }
}

impl Hash {
    /// The constants are the first bits of the roots of the first primes.
    pub fn new() -> Hash {
        let primes: Vec<u64> = (2u64..).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0)).take(64).collect();
        let root = |p: u64, cube: bool| -> u32 {
            // Largest r with r^2 <= p * 2^64, or r^3 <= p * 2^96.
            let (mut lo, mut hi) = (0u128, 1u128 << 36);
            while hi - lo > 1 {
                let m = (lo + hi) / 2;
                let fits = if cube { m * m * m <= (p as u128) << 96 } else { m * m <= (p as u128) << 64 };
                if fits { lo = m } else { hi = m }
            }
            lo as u32
        };
        Hash { start: std::array::from_fn(|i| root(primes[i], false)), k: std::array::from_fn(|i| root(primes[i], true)) }
    }

    pub fn block(&self, h: &mut State, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let a = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let b = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut v = *h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let a = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(self.k[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            v = [a.wrapping_add(s0).wrapping_add(maj), v[0], v[1], v[2], v[3].wrapping_add(a), v[4], v[5], v[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn checksums_are_right() {
        assert_eq!(hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let million = vec![b'a'; 1_000_000];
        assert_eq!(hex(&sha256(&million)), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    #[test]
    fn windows_shows_the_same_version() {
        let rc = include_str!("../assets/app.rc");
        let v = env!("CARGO_PKG_VERSION");
        assert_eq!(rc.matches(&format!("\"{v}\"")).count(), 2);
        assert_eq!(rc.matches(&format!(" {},0", v.replace('.', ","))).count(), 2);
    }

    #[test]
    fn only_the_announced_file_is_accepted() {
        let mut file = b"MZ".to_vec();
        file.resize(200_000, 7);
        let text = format!("version=2.1.0\nsize=200000\nsha256={}\n", hex(&sha256(&file)));
        let l = parse(&text).unwrap();
        assert_eq!(l.version, [2, 1, 0]);
        assert!(genuine(&l, &file));
        file[5000] ^= 1;
        assert!(!genuine(&l, &file));
        assert!(!genuine(&l, &file[..199_999]));
        for bad in ["", "404: Not Found", "version=2.1\nsize=200000\nsha256=00", &text.replace("size=200000", "size=999999999999"), &text.replace("size=200000", "size=-1")] {
            assert!(parse(bad).is_none(), "{bad}");
        }
        assert!(version("2.0.10") > version("2.0.9") && version("2.0.0") > version("1.9.9"));
        assert!(version("2.0.0").is_some() && version("v2").is_none() && version("2.0.0.1").is_none());
    }
}
