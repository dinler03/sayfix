// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Verify Signatures: checks the digital signatures of a PDF offline.
//!
//! A PDF signature covers the whole file except one gap, which holds the
//! signature itself as the hex string of `/Contents`. For every signature this
//! module checks that
//!
//! 1. the signed byte ranges start at the beginning of the file, and the gap
//!    between them is exactly the `/Contents` value of that signature object,
//!    so nothing unsigned can hide there;
//! 2. the CMS signature (RSA PKCS#1 v1.5 or ECDSA P-256/P-384) matches the
//!    signed bytes;
//! 3. the signer's certificate is in date and, if the user added root
//!    certificates, leads to one of them.
//!
//! Revocation and timestamps need a connection and are not checked.

use crate::error::Error;
use crate::syntax;
use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::{SignedData, SignerIdentifier, SignerInfo};
use der::{Decode, Encode};
use lopdf::xref::XrefEntry;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::ops::Range;
use x509_cert::Certificate;

/// More signatures than this are treated as a damaged file.
pub const MAX_SIGNATURES: usize = 32;
/// Largest signature (certificates included) that is read.
pub const MAX_CMS_BYTES: usize = 4 * 1024 * 1024;

/// Whether the signed bytes still match the signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integrity {
    Intact,
    Broken,
    /// A signature format this version cannot check.
    NotSupported,
}

/// How much of the file the signature covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coverage {
    EntireFile,
    /// The file was extended after signing.
    EarlierVersion,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Trusted,
    NotTrusted,
    Unknown,
}

/// The signer's certificate at the time of the check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CertificateDate {
    InDate,
    Expired,
    NotStarted,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct SignatureInfo {
    pub signer: String,
    pub format: String,
    pub integrity: Integrity,
    pub coverage: Coverage,
    pub trust: Trust,
    pub certificate: CertificateDate,
    pub expires: Option<i64>,
    pub signing_time: Option<String>,
    pub uses_sha1: bool,
    pub has_timestamp: bool,
    pub has_long_term_data: bool,
}

#[derive(Debug, Clone)]
pub enum Report {
    Checked(Vec<SignatureInfo>),
    NeedsPassword,
    Unreadable,
}

/// The two signed parts of the file, from `/ByteRange`.
struct SignedParts {
    before: Range<usize>,
    after: Range<usize>,
}

impl SignedParts {
    /// `None` unless there are exactly two parts, in order, inside the file,
    /// and the first starts at byte 0.
    fn read(signature: &Dictionary, file_len: usize) -> Option<Self> {
        let numbers: Vec<usize> = signature
            .get(b"ByteRange")
            .ok()?
            .as_array()
            .ok()?
            .iter()
            .map(|o| o.as_i64().ok().and_then(|n| usize::try_from(n).ok()))
            .collect::<Option<_>>()?;
        let &[0, first, second, length] = numbers.as_slice() else {
            return None;
        };
        let parts = SignedParts {
            before: 0..first,
            after: second..second.checked_add(length)?,
        };
        (first <= second && parts.after.end <= file_len).then_some(parts)
    }

    fn coverage(&self, file_len: usize) -> Coverage {
        if self.after.end == file_len {
            Coverage::EntireFile
        } else {
            Coverage::EarlierVersion
        }
    }

    /// The signature bytes, if the unsigned gap is the `/Contents` string of
    /// the signature object at `offset` and nothing else.
    fn signature_bytes(&self, file: &[u8], offset: usize, number: u32) -> Option<Vec<u8>> {
        let gap = self.before.end..self.after.start;
        let value = syntax::value_span(file, offset, number, b"Contents")?;
        if value != gap || gap.len() > 2 * MAX_CMS_BYTES + 2 {
            return None;
        }
        syntax::hex_string(&file[gap])
    }
}

/// Where an object starts in the file.
fn object_offset(doc: &Document, id: ObjectId) -> Option<usize> {
    match doc.reference_table.get(id.0)? {
        XrefEntry::Normal { offset, .. } => Some(*offset as usize),
        _ => None,
    }
}

const SHA1_FORMAT: &str = "adbe.pkcs7.sha1";
/// Signature formats (`/SubFilter`) that can be checked.
const FORMATS: [&str; 3] = [SHA1_FORMAT, "adbe.pkcs7.detached", "ETSI.CAdES.detached"];

/// Length of the outer DER TLV (signature Contents are zero-padded).
fn der_length(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 2 || bytes[0] != 0x30 {
        return None;
    }
    let first = bytes[1] as usize;
    if first < 0x80 {
        return Some(2 + first);
    }
    let n = first & 0x7f;
    if n == 0 || n > 4 || bytes.len() < 2 + n {
        return None;
    }
    let mut len = 0usize;
    for b in &bytes[2..2 + n] {
        len = (len << 8) | *b as usize;
    }
    Some(2 + n + len).filter(|l| *l <= bytes.len())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Digest {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

fn digest_from_oid(oid: &str) -> Option<Digest> {
    match oid {
        "1.3.14.3.2.26" | "1.2.840.113549.1.1.5" | "1.2.840.10045.4.1" => Some(Digest::Sha1),
        "2.16.840.1.101.3.4.2.1" | "1.2.840.113549.1.1.11" | "1.2.840.10045.4.3.2" => {
            Some(Digest::Sha256)
        }
        "2.16.840.1.101.3.4.2.2" | "1.2.840.113549.1.1.12" | "1.2.840.10045.4.3.3" => {
            Some(Digest::Sha384)
        }
        "2.16.840.1.101.3.4.2.3" | "1.2.840.113549.1.1.13" | "1.2.840.10045.4.3.4" => {
            Some(Digest::Sha512)
        }
        _ => None,
    }
}

fn hash(d: Digest, parts: &[&[u8]]) -> Vec<u8> {
    use sha2_v11::Digest as _;
    match d {
        Digest::Sha1 => {
            let mut h = sha1::Sha1::new();
            for p in parts {
                h.update(p);
            }
            h.finalize().to_vec()
        }
        Digest::Sha256 => {
            let mut h = sha2_v11::Sha256::new();
            for p in parts {
                h.update(p);
            }
            h.finalize().to_vec()
        }
        Digest::Sha384 => {
            let mut h = sha2_v11::Sha384::new();
            for p in parts {
                h.update(p);
            }
            h.finalize().to_vec()
        }
        Digest::Sha512 => {
            let mut h = sha2_v11::Sha512::new();
            for p in parts {
                h.update(p);
            }
            h.finalize().to_vec()
        }
    }
}

/// Verifies `signature` over `message` with the key in `spki_der`.
fn verify_with_key(spki_der: &[u8], digest: Digest, message: &[u8], signature: &[u8]) -> bool {
    let Ok(spki) = spki_der_info(spki_der) else {
        return false;
    };
    let hashed = hash(digest, &[message]);
    match spki.0.as_str() {
        "1.2.840.113549.1.1.1" => {
            use rsa::pkcs8::DecodePublicKey;
            let Ok(key) = rsa::PublicKey::from_public_key_der(spki_der) else {
                return false;
            };
            let scheme = match digest {
                Digest::Sha1 => rsa::Pkcs1v15Sign::new::<sha1::Sha1>(),
                Digest::Sha256 => rsa::Pkcs1v15Sign::new::<sha2_v11::Sha256>(),
                Digest::Sha384 => rsa::Pkcs1v15Sign::new::<sha2_v11::Sha384>(),
                Digest::Sha512 => rsa::Pkcs1v15Sign::new::<sha2_v11::Sha512>(),
            };
            key.verify(scheme, &hashed, signature).is_ok()
        }
        "1.2.840.10045.2.1" => {
            use p256::ecdsa::signature::hazmat::PrehashVerifier;
            match spki.1.as_deref() {
                Some("1.2.840.10045.3.1.7") => {
                    let (Ok(key), Ok(sig)) = (
                        p256::ecdsa::VerifyingKey::from_sec1_bytes(&spki.2),
                        p256::ecdsa::Signature::from_der(signature),
                    ) else {
                        return false;
                    };
                    key.verify_prehash(&hashed, &sig).is_ok()
                }
                Some("1.3.132.0.34") => {
                    let (Ok(key), Ok(sig)) = (
                        p384::ecdsa::VerifyingKey::from_sec1_bytes(&spki.2),
                        p384::ecdsa::Signature::from_der(signature),
                    ) else {
                        return false;
                    };
                    key.verify_prehash(&hashed, &sig).is_ok()
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// (algorithm OID, curve OID, subject public key bits)
fn spki_der_info(
    spki_der: &[u8],
) -> std::result::Result<(String, Option<String>, Vec<u8>), der::Error> {
    let spki = x509_cert::spki::SubjectPublicKeyInfoOwned::from_der(spki_der)?;
    let curve = spki
        .algorithm
        .parameters
        .as_ref()
        .and_then(|p| p.decode_as::<der::asn1::ObjectIdentifier>().ok())
        .map(|o| o.to_string());
    Ok((
        spki.algorithm.oid.to_string(),
        curve,
        spki.subject_public_key.raw_bytes().to_vec(),
    ))
}

fn cert_spki(cert: &Certificate) -> Option<Vec<u8>> {
    cert.tbs_certificate.subject_public_key_info.to_der().ok()
}

fn common_name(cert: &Certificate) -> String {
    for rdn in cert.tbs_certificate.subject.0.iter() {
        for atv in rdn.0.iter() {
            if atv.oid.to_string() == "2.5.4.3" {
                if let Ok(s) = atv.value.decode_as::<der::asn1::Utf8StringRef>() {
                    return s.as_str().to_string();
                }
                if let Ok(s) = atv.value.decode_as::<der::asn1::PrintableStringRef>() {
                    return s.as_str().to_string();
                }
            }
        }
    }
    cert.tbs_certificate.subject.to_string()
}

fn date_status(cert: &Certificate, now: i64) -> CertificateDate {
    let v = &cert.tbs_certificate.validity;
    let nb = v.not_before.to_unix_duration().as_secs() as i64;
    let na = v.not_after.to_unix_duration().as_secs() as i64;
    if now < nb {
        CertificateDate::NotStarted
    } else if now > na {
        CertificateDate::Expired
    } else {
        CertificateDate::InDate
    }
}

/// True when `cert` was signed by `issuer`.
fn signed_by(cert: &Certificate, issuer: &Certificate) -> bool {
    if cert.tbs_certificate.issuer != issuer.tbs_certificate.subject {
        return false;
    }
    let (Ok(tbs), Some(spki)) = (cert.tbs_certificate.to_der(), cert_spki(issuer)) else {
        return false;
    };
    let Some(d) = digest_from_oid(&cert.signature_algorithm.oid.to_string()) else {
        return false;
    };
    verify_with_key(&spki, d, &tbs, cert.signature.raw_bytes())
}

fn chain_trusted(
    signer: &Certificate,
    pool: &[Certificate],
    roots: &[Certificate],
    now: i64,
) -> bool {
    let mut current = signer.clone();
    for _ in 0..10 {
        if date_status(&current, now) != CertificateDate::InDate {
            return false;
        }
        if roots.iter().any(|a| {
            a == &current
                || (signed_by(&current, a) && date_status(a, now) == CertificateDate::InDate)
        }) {
            return true;
        }
        let Some(next) = pool
            .iter()
            .find(|c| *c != &current && signed_by(&current, c))
        else {
            return false;
        };
        current = next.clone();
    }
    false
}

fn find_signer<'a>(certs: &'a [Certificate], sid: &SignerIdentifier) -> Vec<&'a Certificate> {
    certs
        .iter()
        .filter(|c| match sid {
            SignerIdentifier::IssuerAndSerialNumber(isn) => {
                c.tbs_certificate.issuer == isn.issuer
                    && c.tbs_certificate.serial_number == isn.serial_number
            }
            SignerIdentifier::SubjectKeyIdentifier(ski) => {
                c.tbs_certificate.extensions.as_ref().is_some_and(|exts| {
                    exts.iter().any(|e| {
                        e.extn_id.to_string() == "2.5.29.14"
                            && e.extn_value.as_bytes().ends_with(ski.0.as_bytes())
                    })
                })
            }
        })
        .collect()
}

fn attr<'a>(signer: &'a SignerInfo, oid: &str) -> Option<&'a x509_cert::attr::Attribute> {
    signer
        .signed_attrs
        .as_ref()?
        .iter()
        .find(|a| a.oid.to_string() == oid)
}

struct Verified {
    signer: Certificate,
    certs: Vec<Certificate>,
    weak: bool,
    timestamp: bool,
    signing_time: Option<String>,
}

/// Verifies the CMS blob against the signed bytes.
fn verify_cms(cms_bytes: &[u8], signed_parts: &[&[u8]], format: &str) -> Option<Verified> {
    let ci = ContentInfo::from_der(cms_bytes).ok()?;
    if ci.content_type.to_string() != "1.2.840.113549.1.7.2" {
        return None;
    }
    let sd: SignedData = ci.content.decode_as().ok()?;
    let signers: Vec<&SignerInfo> = sd.signer_infos.0.iter().collect();
    if signers.len() != 1 {
        return None;
    }
    let signer = signers[0];
    let certs: Vec<Certificate> = sd
        .certificates
        .as_ref()
        .map(|set| {
            set.0
                .iter()
                .filter_map(|c| {
                    if let CertificateChoices::Certificate(c) = c {
                        Some(c.clone())
                    } else {
                        None
                    }
                })
                .take(17)
                .collect()
        })
        .unwrap_or_default();
    if certs.len() > 16 {
        return None;
    }
    let matches = find_signer(&certs, &signer.sid);
    if matches.len() != 1 {
        return None;
    }
    let cert = matches[0].clone();
    let digest = digest_from_oid(&signer.digest_alg.oid.to_string())?;
    // What the signature must cover.
    let content_digest = if format == SHA1_FORMAT {
        let econtent = sd.encap_content_info.econtent.as_ref()?;
        let claimed = econtent.decode_as::<der::asn1::OctetString>().ok()?;
        if claimed.as_bytes() != hash(Digest::Sha1, signed_parts).as_slice() {
            return None;
        }
        hash(digest, &[claimed.as_bytes()])
    } else {
        hash(digest, signed_parts)
    };
    let spki = cert_spki(&cert)?;
    let signature = signer.signature.as_bytes();
    let ok = match &signer.signed_attrs {
        Some(attrs) => {
            let md = attr(signer, "1.2.840.113549.1.9.4")?;
            let value = md
                .values
                .iter()
                .next()?
                .decode_as::<der::asn1::OctetString>()
                .ok()?;
            if value.as_bytes() != content_digest.as_slice() {
                return None;
            }
            let signed = attrs.to_der().ok()?;
            verify_with_key(&spki, digest, &signed, signature)
        }
        None => {
            // Signature directly over the content: verify the prehash.
            verify_prehashed(&spki, digest, &content_digest, signature)
        }
    };
    if !ok {
        return None;
    }
    let signing_time = attr(signer, "1.2.840.113549.1.9.5")
        .and_then(|a| a.values.iter().next())
        .and_then(|v| v.to_der().ok())
        .and_then(|b| x509_cert::time::Time::from_der(&b).ok())
        .map(|t| {
            let (y, mo, d, h, mi, s) =
                crate::metadata::civil(t.to_unix_duration().as_secs() as i64);
            format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC")
        });
    let timestamp = signer.unsigned_attrs.as_ref().is_some_and(|u| {
        u.iter()
            .any(|a| a.oid.to_string() == "1.2.840.113549.1.9.16.2.14")
    });
    Some(Verified {
        signer: cert,
        certs,
        weak: digest == Digest::Sha1 || format == SHA1_FORMAT,
        timestamp,
        signing_time,
    })
}

fn verify_prehashed(spki_der: &[u8], digest: Digest, hashed: &[u8], signature: &[u8]) -> bool {
    let Ok(info) = spki_der_info(spki_der) else {
        return false;
    };
    if info.0 != "1.2.840.113549.1.1.1" {
        return false;
    }
    use rsa::pkcs8::DecodePublicKey;
    let Ok(key) = rsa::PublicKey::from_public_key_der(spki_der) else {
        return false;
    };
    let scheme = match digest {
        Digest::Sha1 => rsa::Pkcs1v15Sign::new::<sha1::Sha1>(),
        Digest::Sha256 => rsa::Pkcs1v15Sign::new::<sha2_v11::Sha256>(),
        Digest::Sha384 => rsa::Pkcs1v15Sign::new::<sha2_v11::Sha384>(),
        Digest::Sha512 => rsa::Pkcs1v15Sign::new::<sha2_v11::Sha512>(),
    };
    key.verify(scheme, hashed, signature).is_ok()
}

/// Signature objects of the document. Document timestamps are left out.
fn signature_objects(doc: &Document) -> Vec<(ObjectId, &Dictionary)> {
    let has_type = |d: &Dictionary, name: &[u8]| d.has_type(name);
    doc.objects
        .iter()
        .filter_map(|(id, object)| object.as_dict().ok().map(|d| (*id, d)))
        .filter(|(_, d)| !has_type(d, b"DocTimeStamp"))
        .filter(|(_, d)| has_type(d, b"Sig") || (d.has(b"ByteRange") && d.has(b"Contents")))
        .collect()
}

/// Checks every signature in the file. `roots` are the DER certificates the
/// user trusts; `now` is the time of the check in Unix seconds.
pub fn verify(file: &[u8], password: Option<&str>, roots: &[Vec<u8>], now: i64) -> Report {
    let doc = match crate::pdf::open(file, password) {
        Ok(doc) => doc,
        Err(Error::PasswordRequired | Error::WrongPassword) => return Report::NeedsPassword,
        Err(_) => return Report::Unreadable,
    };
    let roots: Vec<Certificate> = roots
        .iter()
        .filter_map(|der| Certificate::from_der(der).ok())
        .collect();
    let signatures = signature_objects(&doc);
    if signatures.len() > MAX_SIGNATURES {
        return Report::Unreadable;
    }
    let long_term = doc.catalog().is_ok_and(|c| c.has(b"DSS"));
    Report::Checked(
        signatures
            .into_iter()
            .map(|(id, signature)| {
                let mut info = check(file, signature, object_offset(&doc, id), id.0, &roots, now);
                info.has_long_term_data = long_term;
                info
            })
            .collect(),
    )
}

fn check(
    file: &[u8],
    signature: &Dictionary,
    offset: Option<usize>,
    number: u32,
    roots: &[Certificate],
    now: i64,
) -> SignatureInfo {
    let format = signature
        .get(b"SubFilter")
        .and_then(Object::as_name)
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .unwrap_or_default();
    let mut info = SignatureInfo {
        signer: String::new(),
        uses_sha1: format == SHA1_FORMAT,
        format,
        integrity: Integrity::Broken,
        coverage: Coverage::Unknown,
        trust: Trust::Unknown,
        certificate: CertificateDate::Unknown,
        expires: None,
        signing_time: None,
        has_timestamp: false,
        has_long_term_data: false,
    };
    let Some(parts) = SignedParts::read(signature, file.len()) else {
        return info;
    };
    info.coverage = parts.coverage(file.len());
    let Some(blob) = offset.and_then(|at| parts.signature_bytes(file, at, number)) else {
        return info;
    };
    if !FORMATS.contains(&info.format.as_str()) {
        info.integrity = Integrity::NotSupported;
        return info;
    }
    let signed = [&file[parts.before], &file[parts.after]];
    let verified =
        der_length(&blob).and_then(|len| verify_cms(&blob[..len], &signed, &info.format));
    let Some(verified) = verified else {
        return info;
    };
    info.integrity = Integrity::Intact;
    info.signer = common_name(&verified.signer);
    info.certificate = date_status(&verified.signer, now);
    let end = &verified.signer.tbs_certificate.validity.not_after;
    info.expires = Some(end.to_unix_duration().as_secs() as i64);
    info.trust = if chain_trusted(&verified.signer, &verified.certs, roots, now) {
        Trust::Trusted
    } else {
        Trust::NotTrusted
    };
    info.uses_sha1 |= verified.weak;
    info.has_timestamp = verified.timestamp;
    info.signing_time = verified.signing_time;
    info
}

/// Loads trusted certificates (DER or PEM) from a directory.
pub fn load_roots(dir: &std::path::Path) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten().take(256) {
        let Ok(bytes) = std::fs::read(entry.path()) else {
            continue;
        };
        if bytes.len() > 1024 * 1024 {
            continue;
        }
        if bytes.starts_with(b"-----BEGIN") {
            let text = String::from_utf8_lossy(&bytes);
            for block in text.split("-----BEGIN CERTIFICATE-----").skip(1) {
                let body: String = block
                    .split("-----END")
                    .next()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                if let Some(der) = base64_decode(&body) {
                    out.push(der);
                }
            }
        } else {
            out.push(bytes);
        }
    }
    out
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}
