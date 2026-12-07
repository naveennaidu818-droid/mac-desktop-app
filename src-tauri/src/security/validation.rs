use url::Url;

const MAX_NOTIFICATION_TITLE_LEN: usize = 120;
const MAX_NOTIFICATION_BODY_LEN: usize = 500;
const MAX_KEY_LEN: usize = 64;
const MAX_SECRET_LEN: usize = 8192;

/// Validates and sanitizes notification title and body text.
pub fn validate_notification(title: &str, body: &str) -> Result<(String, String), String> {
    let clean_title: String = title
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NOTIFICATION_TITLE_LEN)
        .collect();
    let clean_body: String = body
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_NOTIFICATION_BODY_LEN)
        .collect();

    if clean_title.trim().is_empty() {
        return Err("Notification title cannot be empty".to_string());
    }

    Ok((clean_title.trim().to_string(), clean_body.trim().to_string()))
}

/// Validates an external URL before passing it to the OS URL opener.
pub fn validate_external_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err("Invalid URL length".to_string());
    }

    let parsed = Url::parse(trimmed).map_err(|e| format!("Malformed URL: {e}"))?;
    match parsed.scheme() {
        "https" | "http" | "mailto" | "tel" => Ok(parsed),
        other => Err(format!("Disallowed URL scheme: {other}")),
    }
}

/// Validates a keyring entry key (`[A-Za-z0-9._-]`, 1..=64 chars).
pub fn validate_secret_key(key: &str) -> Result<&str, String> {
    if key.is_empty() || key.len() > MAX_KEY_LEN {
        return Err("Secret key length must be 1..=64 characters".to_string());
    }
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err("Secret key contains invalid characters".to_string());
    }
    Ok(key)
}

/// Validates a secret value size before storing in the OS credential vault.
pub fn validate_secret_value(value: &str) -> Result<&str, String> {
    if value.len() > MAX_SECRET_LEN {
        return Err("Secret value exceeds maximum allowed size".to_string());
    }
    Ok(value)
}

/// Validates a `vitelglobal://` deep link and extracts a safe relative path/query.
pub fn validate_deep_link(raw: &str) -> Result<String, String> {
    let parsed = Url::parse(raw.trim()).map_err(|e| format!("Invalid deep link: {e}"))?;
    if parsed.scheme() != "vitelglobal" {
        return Err("Unsupported deep link scheme".to_string());
    }

    let host = parsed.host_str().unwrap_or("");
    let path = parsed.path();
    let mut target = String::from("/");
    if !host.is_empty() {
        target.push_str(host);
    }
    let trimmed_path = path.trim_start_matches('/');
    if !trimmed_path.is_empty() {
        if !target.ends_with('/') {
            target.push('/');
        }
        target.push_str(trimmed_path);
    }
    if let Some(q) = parsed.query() {
        target.push('?');
        target.push_str(q);
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_notification_inputs() {
        let (t, b) = validate_notification("  Incoming Call \x07 ", "From Alice\nExt 101").unwrap();
        assert_eq!(t, "Incoming Call");
        assert_eq!(b, "From Alice\nExt 101");
        assert!(validate_notification("   ", "body").is_err());
    }

    #[test]
    fn validates_external_urls() {
        assert!(validate_external_url("https://vitelglobal.com").is_ok());
        assert!(validate_external_url("mailto:support@vitelglobal.com").is_ok());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn validates_secret_keys() {
        assert!(validate_secret_key("sip.device_id-1").is_ok());
        assert!(validate_secret_key("../bad").is_err());
        assert!(validate_secret_key("").is_err());
    }

    #[test]
    fn parses_vitelglobal_deep_links() {
        let route = validate_deep_link("vitelglobal://meeting/join?id=12345").unwrap();
        assert_eq!(route, "/meeting/join?id=12345");
        assert!(validate_deep_link("https://evil.com/x").is_err());
    }
}
