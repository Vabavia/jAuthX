use crate::model::{normalize, read_limited, Account, Result};
use percent_encoding::percent_decode_str;
use std::{collections::HashMap, io::Cursor, path::Path};
const BAD: &str = "Expected an otpauth TOTP setup QR.";
const MAX: usize = 48 * 1024 * 1024;
fn parse(text: &str) -> Result<Account> {
    let u = url::Url::parse(text).map_err(|_| BAD)?;
    if u.scheme() != "otpauth"
        || !u.host_str().is_some_and(|s| s.eq_ignore_ascii_case("totp"))
        || u.fragment().is_some()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return Err(BAD);
    }
    let mut params = HashMap::new();
    for (k, v) in u.query_pairs() {
        if params.insert(k.to_lowercase(), v.into_owned()).is_some() {
            return Err(BAD);
        }
    }
    for (k, v) in [("algorithm", "SHA1"), ("digits", "6"), ("period", "30")] {
        if params.get(k).is_some_and(|s| !s.eq_ignore_ascii_case(v)) {
            return Err("Only SHA1, 6 digits and 30 seconds are supported.");
        }
    }
    let secret = normalize(params.get("secret").ok_or(BAD)?)?;
    let mut name = percent_decode_str(u.path().strip_prefix('/').ok_or(BAD)?)
        .decode_utf8()
        .map_err(|_| BAD)?
        .trim()
        .to_string();
    if let Some(issuer) = params
        .get("issuer")
        .map(|v| v.trim())
        .filter(|s| !s.is_empty())
    {
        if name.is_empty() {
            name = issuer.into()
        } else if name != issuer && !name.starts_with(&format!("{issuer}:")) {
            name = format!("{issuer}: {name}")
        }
    }
    if name.is_empty() {
        name = "Account".into()
    }
    if name.chars().any(char::is_control) || name.encode_utf16().count() > 256 {
        return Err(BAD);
    }
    Ok(Account {
        name,
        secret,
        prefix: String::new(),
        suffix: String::new(),
    })
}
pub fn file(p: &Path) -> Result<Vec<Account>> {
    scan(&read_limited(p, MAX)?)
}
pub fn scan(b: &[u8]) -> Result<Vec<Account>> {
    const CROP: &str = "Crop the screenshot and try again.";
    const IMAGE: &str = "Cannot open image. Try PNG or JPEG.";
    if b.len() > MAX {
        return Err(CROP);
    }
    let reader = || {
        image::ImageReader::new(Cursor::new(b))
            .with_guessed_format()
            .map_err(|_| IMAGE)
    };
    let (w, h) = reader()?.into_dimensions().map_err(|_| IMAGE)?;
    if w > 16384 || h > 16384 || w * h > 36_000_000 || w.min(h) < 21 {
        return Err(CROP);
    }
    let mut rd = reader()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    rd.limits(limits);
    let rgba = rd.decode().map_err(|_| IMAGE)?.into_rgba8();
    let mut gray = image::GrayImage::from_fn(w, h, |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let l = (u32::from(r) + 2 * u32::from(g) + u32::from(b)) / 4;
        image::Luma([(255 - (255 - l) * u32::from(a) / 255) as u8])
    });
    drop(rgba);
    let mut out = Vec::<Account>::new();
    let mut err = "No setup QR detected. Crop the screenshot.";
    for _ in 0..2 {
        let mut src = rqrr::PreparedImage::prepare(gray.clone());
        for grid in src.detect_grids() {
            if let Ok((_, txt)) = grid.decode() {
                match parse(&txt) {
                    Ok(a) => {
                        if !out.iter().any(|e| e.secret == a.secret) {
                            out.push(a)
                        }
                    }
                    Err(e) => err = e,
                }
            }
        }
        if !out.is_empty() {
            return Ok(out);
        }
        image::imageops::invert(&mut gray);
    }
    Err(err)
}
#[test]
fn setup() {
    let s = "otpauth://totp/a%2Bb?secret=JBSWY3DPEHPK3PXP&issuer=Test";
    assert_eq!(parse(s).unwrap().name, "Test: a+b");
    for p in ["&secret=B", "&period=60", "&digits=8", "&algorithm=MD5"] {
        assert!(parse(&format!("{s}{p}")).is_err())
    }
    assert!(parse(&s.replace("totp", "hotp")).is_err());
}
