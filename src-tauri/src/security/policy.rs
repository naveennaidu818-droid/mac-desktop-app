use url::Url;

/// Primary hosted VitelGlobal application URL.
// Previous hosted app URL: https://desktop.officemeetings.net
pub const HOSTED_APP_URL: &str = "https://desktop.vitelglobal.com/";

/// Hostnames permitted for in-WebView navigation (VitelGlobal + subdomains).
const APPROVED_APP_SUFFIXES: &[&str] = &["officemeetings.net", "vitelglobal.com"];

/// Well-known SSO identity provider hosts allowed during OAuth/SAML login redirects.
/// These hosts NEVER receive Tauri IPC capabilities (restricted in `capabilities/remote.json`).
const APPROVED_SSO_HOSTS: &[&str] = &[
    "login.microsoftonline.com",
    "login.live.com",
    "accounts.google.com",
    "appleid.apple.com",
];

const APPROVED_SSO_SUFFIXES: &[&str] = &["okta.com", "oktapreview.com", "auth0.com", "onelogin.com"];

/// Navigation decision for a target URL requested by the WebView.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationDecision {
    /// Allow navigation inside the application WebView.
    AllowInApp,
    /// Block in-app navigation and open in the user's default system browser.
    OpenExternalBrowser,
    /// Block completely (unsafe scheme such as `javascript:`, `file:`, `data:`).
    Block,
}

fn host_matches_suffix(host: &str, suffix: &str) -> bool {
    host.eq_ignore_ascii_case(suffix)
        || (host.len() > suffix.len()
            && host.to_ascii_lowercase().ends_with(&format!(".{}", suffix)))
}

/// Returns true if the URL points to the embedded offline/recovery UI.
pub fn is_local_fallback_url(url: &Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", Some("localhost")) => true,
        ("http", Some("tauri.localhost")) => true,
        ("https", Some("tauri.localhost")) => true,
        _ => false,
    }
}

/// Returns true if the URL is an approved VitelGlobal origin allowed to invoke native IPC.
pub fn is_trusted_ipc_origin(url: &Url) -> bool {
    if is_local_fallback_url(url) {
        return true;
    }
    if url.scheme() != "https" {
        return false;
    }
    match url.host_str() {
        Some(host) => APPROVED_APP_SUFFIXES
            .iter()
            .any(|suffix| host_matches_suffix(host, suffix)),
        None => false,
    }
}

/// Evaluates whether a WebView navigation should proceed in-app, open externally, or be blocked.
pub fn classify_navigation(url: &Url) -> NavigationDecision {
    if is_local_fallback_url(url) {
        return NavigationDecision::AllowInApp;
    }

    match url.scheme() {
        "https" => {
            let Some(host) = url.host_str() else {
                return NavigationDecision::Block;
            };

            if APPROVED_APP_SUFFIXES
                .iter()
                .any(|suffix| host_matches_suffix(host, suffix))
            {
                return NavigationDecision::AllowInApp;
            }

            if APPROVED_SSO_HOSTS
                .iter()
                .any(|sso| host.eq_ignore_ascii_case(sso))
                || APPROVED_SSO_SUFFIXES
                    .iter()
                    .any(|suffix| host_matches_suffix(host, suffix))
            {
                return NavigationDecision::AllowInApp;
            }

            NavigationDecision::OpenExternalBrowser
        }
        "http" => {
            // Never load cleartext HTTP inside the application WebView; hand off to browser if needed.
            NavigationDecision::OpenExternalBrowser
        }
        "mailto" | "tel" => NavigationDecision::OpenExternalBrowser,
        "blob" | "about" => NavigationDecision::AllowInApp,
        _ => NavigationDecision::Block,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_vitelglobal_https_in_app() {
        let u = Url::parse("https://desktop.vitelglobal.com/login").unwrap();
        assert_eq!(classify_navigation(&u), NavigationDecision::AllowInApp);
        assert!(is_trusted_ipc_origin(&u));
    }

    #[test]
    fn allows_sso_in_app_without_ipc_trust() {
        let u = Url::parse("https://login.microsoftonline.com/common/oauth2/v2.0/authorize").unwrap();
        assert_eq!(classify_navigation(&u), NavigationDecision::AllowInApp);
        assert!(!is_trusted_ipc_origin(&u));
    }

    #[test]
    fn opens_untrusted_external_urls_in_system_browser() {
        let u = Url::parse("https://example.com/docs").unwrap();
        assert_eq!(classify_navigation(&u), NavigationDecision::OpenExternalBrowser);
        assert!(!is_trusted_ipc_origin(&u));
    }

    #[test]
    fn blocks_dangerous_schemes() {
        let js = Url::parse("javascript:alert(1)").unwrap();
        assert_eq!(classify_navigation(&js), NavigationDecision::Block);
        let file = Url::parse("file:///C:/Windows/System32/cmd.exe").unwrap();
        assert_eq!(classify_navigation(&file), NavigationDecision::Block);
    }

    #[test]
    fn rejects_suffix_spoofing() {
        let spoof = Url::parse("https://evil-officemeetings.net/").unwrap();
        assert_eq!(
            classify_navigation(&spoof),
            NavigationDecision::OpenExternalBrowser
        );
        assert!(!is_trusted_ipc_origin(&spoof));
    }
}
