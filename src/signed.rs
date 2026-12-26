//! The note that comes with each new version: what is new, and a signature of the file to install.
//!
//! The first line is the signature of all that follows it. Only the owner of DotCrew has the key that makes
//! signatures, so neither a changed download nor a stolen GitHub account can bring another program in here.
//! `examples/sign_update.rs` writes these notes.

use ed25519_compact::{PublicKey, Signature};
use serde::{Deserialize, Serialize};

/// The public half of the key. The other half is not in this repository.
pub const KEY: &str = "ad366579bf028dcfecd88618e0deebd73f226980bf51f8919dc3d6ee85095d29";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    /// "0.1.4"
    pub version: String,
    /// "mac" or "windows"
    pub system: String,
    pub file: String,
    pub size: u64,
    /// Of the file, together with the version.
    pub signature: String,
    /// What is new, one short line each.
    pub ko: Vec<String>,
    pub en: Vec<String>,
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    (text.len() % 2 == 0 && text.bytes().all(|b| b.is_ascii_hexdigit())).then(|| (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect())
}

fn is_signed(message: &[u8], signature: &str, key: &str) -> bool {
    let key = from_hex(key).and_then(|k| PublicKey::from_slice(&k).ok());
    let signature = from_hex(signature).and_then(|s| Signature::from_slice(&s).ok());
    matches!((key, signature), (Some(k), Some(s)) if k.verify(message, &s).is_ok())
}

/// What is signed for a file. With the version, an old file cannot be passed off as a new one.
fn file_message(version: &str, bytes: &[u8]) -> Vec<u8> {
    [format!("DotCrew file {version}\n").as_bytes(), bytes].concat()
}

impl Offer {
    /// `None` if the owner of the key did not write this.
    pub fn read(text: &str, key: &str) -> Option<Offer> {
        let (signature, rest) = text.split_once('\n')?;
        if !is_signed(rest.as_bytes(), signature, key) {
            return None;
        }
        let offer: Offer = serde_json::from_str(rest).ok()?;
        // The name becomes a part of an address and of a path.
        let plain = offer.file.starts_with("DotCrew-") && offer.file.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c));
        plain.then_some(offer)
    }

    pub fn is_file(&self, bytes: &[u8], key: &str) -> bool {
        bytes.len() as u64 == self.size && is_signed(&file_message(&self.version, bytes), &self.signature, key)
    }
}

/// Writing notes: only for the tool and the tests.
#[allow(dead_code)]
pub mod write {
    use super::*;
    use ed25519_compact::{KeyPair, Seed};

    pub fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn pair(secret: &str) -> Option<KeyPair> {
        Some(KeyPair::from_seed(Seed::from_slice(&from_hex(secret)?).ok()?))
    }

    pub fn public_key(secret: &str) -> Option<String> {
        Some(hex(&*pair(secret)?.pk))
    }

    /// Fills in the size and the signature, and gives the text of the note.
    pub fn note(mut offer: Offer, bytes: &[u8], secret: &str) -> Option<String> {
        let key = pair(secret)?.sk;
        offer.size = bytes.len() as u64;
        offer.signature = hex(&*key.sign(file_message(&offer.version, bytes), None));
        let rest = serde_json::to_string_pretty(&offer).ok()?;
        Some(format!("{}\n{rest}", hex(&*key.sign(&rest, None))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0707070707070707070707070707070707070707070707070707070707070707";

    fn offer(file: &str) -> Offer {
        let line = |s: &str| vec![s.to_string()];
        Offer { version: "0.2.0".into(), system: "mac".into(), file: file.into(), size: 0, signature: String::new(), ko: line("새 카드"), en: line("A new card") }
    }

    #[test]
    fn only_the_owner_can_offer_a_version() {
        let key = write::public_key(SECRET).unwrap();
        let text = write::note(offer("DotCrew-0.2.0.dmg"), b"program", SECRET).unwrap();
        let read = Offer::read(&text, &key).unwrap();
        assert_eq!((read.version.as_str(), read.ko[0].as_str(), read.size), ("0.2.0", "새 카드", 7));
        assert!(read.is_file(b"program", &key));
        assert!(!read.is_file(b"progrbm", &key) && !read.is_file(b"program ", &key));
        // An old file under a new number, a changed line, another key, and no signature at all.
        assert!(!Offer { version: "0.3.0".into(), ..read.clone() }.is_file(b"program", &key));
        assert_eq!(Offer::read(&text.replace("0.2.0", "0.3.0"), &key), None);
        assert_eq!(Offer::read(&text, &write::public_key(&SECRET.replace('7', "8")).unwrap()), None);
        assert_eq!(Offer::read(&text, KEY), None);
        for other in ["", "\n", "ab\n{}", "zz\n{}", &text[1..], text.split_once('\n').unwrap().1] {
            assert_eq!(Offer::read(other, &key), None);
        }
        for name in ["../DotCrew-1", "DotCrew-/../x", "DotCrew-a\\b", "other.dmg"] {
            assert_eq!(Offer::read(&write::note(offer(name), b"", SECRET).unwrap(), &key), None, "{name}");
        }
    }

    #[test]
    fn the_key_in_the_program_is_one() {
        assert!(from_hex(KEY).is_some_and(|k| PublicKey::from_slice(&k).is_ok()));
    }

    /// The files of a release, before and after it is public: `VERIFY=<note>=<file>,…`.
    #[test]
    #[ignore = "needs the files of a release"]
    fn signed_files_are_good() {
        for pair in std::env::var("VERIFY").unwrap().split(',') {
            let (note, file) = pair.split_once('=').unwrap();
            let offer = Offer::read(&std::fs::read_to_string(note).unwrap(), KEY).expect("signature");
            let mut bytes = std::fs::read(file).unwrap();
            assert!(offer.is_file(&bytes, KEY), "file");
            *bytes.last_mut().unwrap() ^= 1;
            assert!(!offer.is_file(&bytes, KEY), "a changed file");
            println!("good: {} {}", offer.file, offer.version);
        }
    }
}
