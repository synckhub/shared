//! The Windows appcast: the newest installer, its length and its signature.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signature, VerifyingKey};
use url::Url;

use super::numbers;

const SPARKLE: &str = "http://www.andymatuschak.org/xml-namespaces/sparkle";

#[derive(Clone)]
pub(super) struct Installer {
    pub(super) version: String,
    pub(super) url: Url,
    length: u64,
    signature: Signature,
}

/// The newest installer in the feed, if it is newer than `current`.
pub(super) fn latest(
    xml: &str,
    current: &str,
    feed: &Url,
) -> Result<Option<Installer>, &'static str> {
    let document = roxmltree::Document::parse(xml).map_err(|_| "invalid appcast XML")?;
    let mut newest = None;
    let mut version = numbers(current).ok_or("invalid running version")?;
    for enclosure in document.descendants().filter(|node| {
        node.has_tag_name("enclosure") && node.attribute((SPARKLE, "os")) == Some("windows-x64")
    }) {
        let candidate = enclosure
            .attribute((SPARKLE, "version"))
            .and_then(numbers)
            .ok_or("invalid installer version")?;
        if candidate > version {
            version = candidate;
            newest = Some(enclosure);
        }
    }
    let Some(enclosure) = newest else {
        return Ok(None);
    };
    let url = enclosure
        .attribute("url")
        .and_then(|url| Url::parse(url).ok())
        .filter(|url| {
            // Only a test feed on this computer is not encrypted.
            url.scheme() == "https" || url.origin() == feed.origin()
        })
        .ok_or("invalid installer URL")?;
    let length = enclosure
        .attribute("length")
        .and_then(|length| length.parse().ok())
        .ok_or("invalid installer length")?;
    let signature = enclosure
        .attribute((SPARKLE, "edSignature"))
        .and_then(decode)
        .map(|signature| Signature::from_bytes(&signature))
        .ok_or("invalid installer signature")?;
    let (major, minor, patch) = version;
    Ok(Some(Installer {
        version: format!("{major}.{minor}.{patch}"),
        url,
        length,
        signature,
    }))
}

pub(super) fn key(encoded: &str) -> Option<VerifyingKey> {
    VerifyingKey::from_bytes(&decode(encoded)?).ok()
}

fn decode<const N: usize>(encoded: &str) -> Option<[u8; N]> {
    STANDARD.decode(encoded).ok()?.try_into().ok()
}

impl Installer {
    pub(super) fn verify(&self, bytes: &[u8], key: &VerifyingKey) -> Result<(), &'static str> {
        if bytes.len() as u64 != self.length {
            return Err("installer length mismatch");
        }
        key.verify_strict(bytes, &self.signature)
            .map_err(|_| "installer signature mismatch")
    }
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer as _, SigningKey};

    use super::*;

    #[test]
    fn the_newest_installer_is_taken_only_with_its_signature() {
        let signing = SigningKey::from_bytes(&[42; 32]);
        let payload = b"installer";
        let signature = STANDARD.encode(signing.sign(payload).to_bytes());
        let xml = format!(
            r#"<rss xmlns:s="{SPARKLE}"><channel>
                <item><enclosure s:os="windows-x64" s:version="1.2.10"
                    url="http://localhost:8765/update.exe" length="{}" s:edSignature="{signature}"/></item>
                <item><enclosure s:os="windows-x64" s:version="1.2.9"/></item>
                <item><enclosure s:os="windows-arm64" s:version="1.2.11"/></item>
            </channel></rss>"#,
            payload.len()
        );
        let feed = Url::parse("http://localhost:8765/appcast-windows-x64.xml").unwrap();
        let update = latest(&xml, "1.2.8", &feed).unwrap().unwrap();
        assert_eq!(update.version, "1.2.10");
        assert_eq!(update.url.path(), "/update.exe");
        let key = key(&STANDARD.encode(signing.verifying_key().to_bytes())).unwrap();
        assert!(update.verify(payload, &key).is_ok());
        assert!(update.verify(b"wrong", &key).is_err());
        assert!(update.verify(b"Installer", &key).is_err());
        assert!(latest(&xml, "1.2.10", &feed).unwrap().is_none());
        assert!(latest(&xml, "2.0.0", &feed).unwrap().is_none());
        let remote = xml.replace("localhost:8765/update.exe", "example.com/update.exe");
        assert!(latest(&remote, "1.2.8", &feed).is_err());
        assert!(latest(&xml.replace("1.2.10", "1.2"), "1.2.8", &feed).is_err());
    }
}
