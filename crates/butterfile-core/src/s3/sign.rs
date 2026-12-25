//! Signs requests with AWS Signature Version 4. The secret itself is never sent.

use ring::{digest, hmac};

use crate::Secret;

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sha256(content: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, content).as_ref())
}

/// The day of a Unix time as year, month and day, and the seconds left.
fn civil(seconds: u64) -> (i64, u64, u64, u64) {
    // Howard Hinnant's `civil_from_days`.
    let days = (seconds / 86_400) as i64 + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year + era * 400 + i64::from(month <= 2), month as u64, day as u64, seconds % 86_400)
}

/// Such as `20130524T000000Z`.
pub fn stamp(seconds: u64) -> String {
    let (year, month, day, rest) = civil(seconds);
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z", rest / 3600, rest / 60 % 60, rest % 60)
}

/// Unix time of a date such as `2024-05-14T16:51:07.000Z`.
pub fn parse_time(text: &str) -> Option<u32> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let year = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    u32::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

pub struct Signed<'a> {
    pub method: &'a str,
    /// Path and query as they are sent, already encoded; the query is sorted.
    pub path: &'a str,
    pub query: &'a str,
    /// Lower-case names in alphabetical order. All of them are signed.
    pub headers: &'a [(String, String)],
    pub body_hash: &'a str,
    pub region: &'a str,
    pub stamp: &'a str,
}

/// The value of the `Authorization` header.
pub fn authorization(request: &Signed, key_id: &str, secret: &Secret) -> String {
    let headers: String = request.headers.iter().map(|(name, value)| format!("{name}:{}\n", value.trim())).collect();
    let names = request.headers.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(";");
    let Signed { method, path, query, body_hash, region, stamp, .. } = request;
    let canonical = format!("{method}\n{path}\n{query}\n{headers}\n{names}\n{body_hash}");
    let day = &stamp[..8];
    let scope = format!("{day}/{region}/s3/aws4_request");
    let text = format!("AWS4-HMAC-SHA256\n{stamp}\n{scope}\n{}", sha256(canonical.as_bytes()));

    let sign = |key: &[u8], data: &str| hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), data.as_bytes());
    let mut key = sign(format!("AWS4{}", secret.expose()).as_bytes(), day);
    for part in [region, "s3", "aws4_request"] {
        key = sign(key.as_ref(), part);
    }
    let signature = hex(sign(key.as_ref(), &text).as_ref());
    format!("AWS4-HMAC-SHA256 Credential={key_id}/{scope},SignedHeaders={names},Signature={signature}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(stamp(1_369_353_600), "20130524T000000Z");
        for (text, seconds) in
            [("1970-01-01T00:00:00.000Z", 0), ("2013-05-24T00:00:00Z", 1_369_353_600), ("2024-02-29T23:59:59.000Z", 1_709_251_199)]
        {
            assert_eq!(parse_time(text), Some(seconds), "{text}");
            assert_eq!(stamp(seconds.into()), text.replace(['-', ':'], "").replace(".000", ""));
        }
        assert_eq!(parse_time("yesterday"), None);
    }

    /// The examples from "Authenticating Requests: Using the Authorization Header" in Amazon's docs.
    #[test]
    fn matches_the_examples_of_amazon() {
        let secret = Secret::new("wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY");
        let empty = sha256(b"");
        let header = |name: &str, value: &str| (name.to_owned(), value.to_owned());
        let sign = |path, query, extra: Vec<(String, String)>| {
            let mut headers = vec![
                header("host", "examplebucket.s3.amazonaws.com"),
                header("x-amz-content-sha256", &empty),
                header("x-amz-date", "20130524T000000Z"),
            ];
            headers.extend(extra);
            headers.sort();
            let request = Signed {
                method: "GET", path, query, headers: &headers, body_hash: &empty, region: "us-east-1", stamp: "20130524T000000Z",
            };
            authorization(&request, "AKIAIOSFODNN7EXAMPLE", &secret).rsplit_once('=').unwrap().1.to_owned()
        };
        assert_eq!(
            sign("/test.txt", "", vec![header("range", "bytes=0-9")]),
            "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );
        assert_eq!(sign("/", "lifecycle=", vec![]), "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543");
        assert_eq!(
            sign("/", "max-keys=2&prefix=J", vec![]),
            "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"
        );
    }
}
