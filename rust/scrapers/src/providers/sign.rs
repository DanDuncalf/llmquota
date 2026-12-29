//! Pure-Rust request signing helpers (AWS SigV4, Volcengine V4, Tencent TC3,
//! Baidu BCE v1) built solely on `sha2` and `jiff`.

use sha2::{Digest, Sha256};

/// Encode bytes as lowercase hexadecimal.
pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// Lowercase hex SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    hex_lower(digest.as_slice())
}

/// RFC 2104 HMAC-SHA256 with a 64-byte block size.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        block[..32].copy_from_slice(hashed.as_slice());
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= block[i];
        opad[i] ^= block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    outer.finalize().into()
}

/// RFC 3986 percent-encoding: leaves `A-Za-z0-9-_.~` unencoded, uppercase `%XX`.
pub fn uri_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// UTC timestamp components derived from epoch milliseconds:
/// `(YYYYMMDD, YYYYMMDDTHHMMSSZ, YYYY-MM-DD, epoch_sec)`.
pub fn utc_parts(now_ms: i64) -> (String, String, String, i64) {
    let z = jiff::Timestamp::from_millisecond(now_ms)
        .unwrap_or_default()
        .to_zoned(jiff::tz::TimeZone::UTC);
    let (y, m, d) = (z.year(), z.month(), z.day());
    let (hh, mm, ss) = (z.hour(), z.minute(), z.second());
    let yyyymmdd = format!("{y:04}{m:02}{d:02}");
    let amz_date = format!("{y:04}{m:02}{d:02}T{hh:02}{mm:02}{ss:02}Z");
    let date_hyphen = format!("{y:04}-{m:02}-{d:02}");
    (yyyymmdd, amz_date, date_hyphen, now_ms.div_euclid(1000))
}

/// UTC RFC 3339 timestamp with second precision (`YYYY-MM-DDTHH:MM:SSZ`).
pub fn utc_rfc3339_sec(now_ms: i64) -> String {
    let z = jiff::Timestamp::from_millisecond(now_ms)
        .unwrap_or_default()
        .to_zoned(jiff::tz::TimeZone::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        z.year(),
        z.month(),
        z.day(),
        z.hour(),
        z.minute(),
        z.second()
    )
}

fn trim_collapse(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for c in s.trim().chars() {
        if c == ' ' || c == '\t' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(c);
            prev_space = false;
        }
    }
    out
}

fn canonical_headers(headers: &[(&str, &str)]) -> (String, String) {
    let mut pairs: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), trim_collapse(v)))
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));

    let mut canon = String::new();
    let mut names = Vec::with_capacity(pairs.len());
    for (k, v) in &pairs {
        canon.push_str(k);
        canon.push(':');
        canon.push_str(v);
        canon.push('\n');
        names.push(k.as_str());
    }
    (canon, names.join(";"))
}

fn sign_v4_family(
    algorithm: &str,
    secret_prefix: &[u8],
    terminator: &str,
    method: &str,
    canonical_uri: &str,
    canonical_query: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    amz_date: &str,
    date_stamp: &str,
    region: &str,
    service: &str,
    access_key: &str,
    secret_key: &str,
) -> String {
    let (canon_headers, signed_headers) = canonical_headers(headers);
    let payload_hash = sha256_hex(body);
    // `canon_headers` already ends with '\n', so the extra '\n' gives the required blank line.
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_query}\n{canon_headers}\n{signed_headers}\n{payload_hash}"
    );
    let scope = format!("{date_stamp}/{region}/{service}/{terminator}");
    let string_to_sign = format!(
        "{algorithm}\n{amz_date}\n{scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let mut initial = Vec::with_capacity(secret_prefix.len() + secret_key.len());
    initial.extend_from_slice(secret_prefix);
    initial.extend_from_slice(secret_key.as_bytes());

    let k_date = hmac_sha256(&initial, date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, terminator.as_bytes());
    let signature = hex_lower(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    format!(
        "{algorithm} Credential={access_key}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
    )
}

/// AWS Signature Version 4 `Authorization` header value.
#[allow(clippy::too_many_arguments)]
pub fn aws_sigv4(
    method: &str,
    canonical_uri: &str,
    canonical_query: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    amz_date: &str,
    date_stamp: &str,
    region: &str,
    service: &str,
    access_key: &str,
    secret_key: &str,
) -> String {
    sign_v4_family(
        "AWS4-HMAC-SHA256",
        b"AWS4",
        "aws4_request",
        method,
        canonical_uri,
        canonical_query,
        headers,
        body,
        amz_date,
        date_stamp,
        region,
        service,
        access_key,
        secret_key,
    )
}

/// Volcengine Signature V4 `Authorization` header value.
/// Differs from AWS SigV4: no prefix on `secret_key`, terminator `request`,
/// algorithm `HMAC-SHA256`.
#[allow(clippy::too_many_arguments)]
pub fn volcengine_v4(
    method: &str,
    canonical_uri: &str,
    canonical_query: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    x_date: &str,
    date_stamp: &str,
    region: &str,
    service: &str,
    access_key: &str,
    secret_key: &str,
) -> String {
    sign_v4_family(
        "HMAC-SHA256",
        b"",
        "request",
        method,
        canonical_uri,
        canonical_query,
        headers,
        body,
        x_date,
        date_stamp,
        region,
        service,
        access_key,
        secret_key,
    )
}

/// Tencent Cloud TC3-HMAC-SHA256 `Authorization` header value.
/// Signs `content-type;host;x-tc-action` with scope `{YYYY-MM-DD}/{service}/tc3_request`.
#[allow(clippy::too_many_arguments)]
pub fn tencent_tc3(
    method: &str,
    host: &str,
    content_type: &str,
    action: &str,
    body: &[u8],
    timestamp: i64,
    date_hyphen: &str,
    service: &str,
    secret_id: &str,
    secret_key: &str,
) -> String {
    let ct_lower = content_type.trim().to_ascii_lowercase();
    let host_lower = host.trim().to_ascii_lowercase();
    let action_lower = action.trim().to_ascii_lowercase();
    let canon_headers = format!("content-type:{ct_lower}\nhost:{host_lower}\nx-tc-action:{action_lower}\n");
    let signed_headers = "content-type;host;x-tc-action";
    let payload_hash = sha256_hex(body);
    let canonical_request = format!("{method}\n/\n\n{canon_headers}\n{signed_headers}\n{payload_hash}");
    let scope = format!("{date_hyphen}/{service}/tc3_request");
    let string_to_sign = format!(
        "TC3-HMAC-SHA256\n{timestamp}\n{scope}\n{}",
        sha256_hex(canonical_request.as_bytes())
    );

    let mut initial = Vec::with_capacity(3 + secret_key.len());
    initial.extend_from_slice(b"TC3");
    initial.extend_from_slice(secret_key.as_bytes());
    let k_date = hmac_sha256(&initial, date_hyphen.as_bytes());
    let k_service = hmac_sha256(&k_date, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, b"tc3_request");
    let signature = hex_lower(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    format!(
        "TC3-HMAC-SHA256 Credential={secret_id}/{scope}, SignedHeaders={signed_headers}, Signature={signature}"
    )
}

/// Baidu BCE v1 `Authorization` header value.
/// Uses the 64-byte ASCII lowercase hex signing key, no trailing newline on
/// canonical headers, and no body hash.
pub fn baidu_bce_v1(
    method: &str,
    canonical_uri: &str,
    canonical_query: &str,
    host: &str,
    bce_date: &str,
    access_key: &str,
    secret_key: &str,
) -> String {
    let auth_prefix = format!("bce-auth-v1/{access_key}/{bce_date}/1800");
    let signing_key = hex_lower(&hmac_sha256(secret_key.as_bytes(), auth_prefix.as_bytes()));
    let signed_headers = "host;x-bce-date";
    let canon_headers = format!("host:{}\nx-bce-date:{}", uri_encode(host.trim()), uri_encode(bce_date.trim()));
    let canonical_request = format!("{method}\n{canonical_uri}\n{canonical_query}\n{canon_headers}");
    let signature = hex_lower(&hmac_sha256(signing_key.as_bytes(), canonical_request.as_bytes()));
    format!("{auth_prefix}/{signed_headers}/{signature}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_hex() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(hex_lower(&[0x00, 0x0f, 0xab, 0xff]), "000fabff");
    }

    #[test]
    fn rfc4231_hmac_sha256_vectors() {
        // Test Case 1
        let k1 = [0x0bu8; 20];
        assert_eq!(
            hex_lower(&hmac_sha256(&k1, b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        // Test Case 2
        assert_eq!(
            hex_lower(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Test Case 6 (key longer than 64-byte block size)
        let k6 = [0xaau8; 131];
        assert_eq!(
            hex_lower(&hmac_sha256(
                &k6,
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn uri_encode_and_utc_parts() {
        assert_eq!(uri_encode("a-Z_0.9~:/ ?"), "a-Z_0.9~%3A%2F%20%3F");
        let (ymd, amz, hyp, sec) = utc_parts(1_700_000_000_000);
        assert_eq!(ymd, "20231114");
        assert_eq!(amz, "20231114T221320Z");
        assert_eq!(hyp, "2023-11-14");
        assert_eq!(sec, 1_700_000_000);
        assert_eq!(utc_rfc3339_sec(1_700_000_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn aws_sigv4_is_deterministic_and_sorts_headers() {
        let h1 = [
            ("X-Amz-Date", "20231114T221320Z"),
            ("Host", "servicequotas.us-east-1.amazonaws.com"),
            ("Content-Type", "application/x-amz-json-1.1"),
            ("X-Amz-Security-Token", "tok"),
        ];
        let h2 = [
            ("host", "servicequotas.us-east-1.amazonaws.com"),
            ("content-type", "application/x-amz-json-1.1"),
            ("x-amz-security-token", "tok"),
            ("x-amz-date", "20231114T221320Z"),
        ];
        let a1 = aws_sigv4(
            "POST",
            "/",
            "",
            &h1,
            br#"{"ServiceCode":"bedrock"}"#,
            "20231114T221320Z",
            "20231114",
            "us-east-1",
            "servicequotas",
            "AKIAEXAMPLE",
            "SECRETEXAMPLE",
        );
        let a2 = aws_sigv4(
            "POST",
            "/",
            "",
            &h2,
            br#"{"ServiceCode":"bedrock"}"#,
            "20231114T221320Z",
            "20231114",
            "us-east-1",
            "servicequotas",
            "AKIAEXAMPLE",
            "SECRETEXAMPLE",
        );
        assert_eq!(a1, a2);
        assert!(a1.starts_with(
            "AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20231114/us-east-1/servicequotas/aws4_request, SignedHeaders=content-type;host;x-amz-date;x-amz-security-token, Signature="
        ));
        assert_eq!(a1.rsplit("Signature=").next().unwrap().len(), 64);
    }

    #[test]
    fn volcengine_v4_differs_from_aws_sigv4() {
        let headers = [
            ("Host", "billing.volcengineapi.com"),
            ("Content-Type", "application/json"),
            ("X-Date", "20231114T221320Z"),
        ];
        let v = volcengine_v4(
            "POST",
            "/",
            "Action=QueryBalanceAcct&Version=2022-01-01",
            &headers,
            b"{}",
            "20231114T221320Z",
            "20231114",
            "cn-north-1",
            "billing",
            "AK",
            "SK",
        );
        assert!(v.starts_with(
            "HMAC-SHA256 Credential=AK/20231114/cn-north-1/billing/request, SignedHeaders=content-type;host;x-date, Signature="
        ));
        // Recompute independently to lock down no-"AWS4" prefix + "request" terminator.
        let canon = format!(
            "POST\n/\nAction=QueryBalanceAcct&Version=2022-01-01\ncontent-type:application/json\nhost:billing.volcengineapi.com\nx-date:20231114T221320Z\n\ncontent-type;host;x-date\n{}",
            sha256_hex(b"{}")
        );
        let sts = format!(
            "HMAC-SHA256\n20231114T221320Z\n20231114/cn-north-1/billing/request\n{}",
            sha256_hex(canon.as_bytes())
        );
        let k = hmac_sha256(
            &hmac_sha256(
                &hmac_sha256(&hmac_sha256(b"SK", b"20231114"), b"cn-north-1"),
                b"billing",
            ),
            b"request",
        );
        let expected_sig = hex_lower(&hmac_sha256(&k, sts.as_bytes()));
        assert!(v.ends_with(&format!("Signature={expected_sig}")));
    }

    #[test]
    fn tencent_tc3_matches_spec() {
        let auth = tencent_tc3(
            "POST",
            "billing.tencentcloudapi.com",
            "application/json; charset=utf-8",
            "DescribeAccountBalance",
            b"{}",
            1_700_000_000,
            "2023-11-14",
            "billing",
            "SID",
            "SKEY",
        );
        let canon = format!(
            "POST\n/\n\ncontent-type:application/json; charset=utf-8\nhost:billing.tencentcloudapi.com\nx-tc-action:describeaccountbalance\n\ncontent-type;host;x-tc-action\n{}",
            sha256_hex(b"{}")
        );
        let sts = format!(
            "TC3-HMAC-SHA256\n1700000000\n2023-11-14/billing/tc3_request\n{}",
            sha256_hex(canon.as_bytes())
        );
        let k = hmac_sha256(
            &hmac_sha256(&hmac_sha256(b"TC3SKEY", b"2023-11-14"), b"billing"),
            b"tc3_request",
        );
        let expected_sig = hex_lower(&hmac_sha256(&k, sts.as_bytes()));
        assert_eq!(
            auth,
            format!(
                "TC3-HMAC-SHA256 Credential=SID/2023-11-14/billing/tc3_request, SignedHeaders=content-type;host;x-tc-action, Signature={expected_sig}"
            )
        );
    }

    #[test]
    fn baidu_bce_v1_uses_hex_signing_key() {
        let auth = baidu_bce_v1(
            "POST",
            "/v1/finance/cash/balance",
            "",
            "billing.baidubce.com",
            "2023-11-14T22:13:20Z",
            "AK",
            "SK",
        );
        let prefix = "bce-auth-v1/AK/2023-11-14T22:13:20Z/1800";
        let signing_key = hex_lower(&hmac_sha256(b"SK", prefix.as_bytes()));
        assert_eq!(signing_key.len(), 64);
        let canon = "POST\n/v1/finance/cash/balance\n\nhost:billing.baidubce.com\nx-bce-date:2023-11-14T22%3A13%3A20Z";
        let sig = hex_lower(&hmac_sha256(signing_key.as_bytes(), canon.as_bytes()));
        assert_eq!(auth, format!("{prefix}/host;x-bce-date/{sig}"));
    }
}
