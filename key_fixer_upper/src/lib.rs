use std::{
    collections::HashSet,
    fmt::Display,
    hash::{Hash, Hasher},
};

use itertools::Itertools;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone)]
#[cfg_attr(debug_assertions, derive(Debug))]
pub struct Key {
    pub algo: String,
    pub bin: String,
    pub metadata: Vec<String>,
}

#[derive(Serialize, Deserialize, PartialEq, Clone)]
pub struct InjectedKeys(pub HashSet<Key>);

impl InjectedKeys {
    pub fn from_vec(v: Vec<Key>) -> Self {
        let r: HashSet<Key> = v.iter().cloned().collect();
        for key in v.iter().duplicates() {
            eprintln!("Warning: Duplicate Injected Key {}", key);
        }
        Self(r)
    }
}

impl PartialEq for Key {
    fn eq(&self, other: &Self) -> bool {
        // Key identity is the public key material. Metadata is descriptive and may
        // differ when the same key is observed through different inputs.
        let r = self.algo == other.algo && self.bin == other.bin;
        if r && self.metadata != other.metadata {
            eprintln!(
                "Warning: Identical Keys with Different Metadata {} and {}",
                self, other
            );
        }
        r
    }
}
impl Eq for Key {}

impl Hash for Key {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.algo.hash(state);
        self.bin.hash(state);
    }
}

impl Display for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({:?}, \"{} {}\")", self.metadata, self.algo, self.bin)
    }
}

impl From<&str> for Key {
    fn from(s: &str) -> Self {
        let c = s.split_whitespace().collect::<Vec<_>>();
        if c.len() < 2 || !looks_like_ssh_key_algorithm(c[0]) || !is_base64_blob(c[1]) {
            panic!("Invalid PubKey String (must contain '<algo_name> <base64key> <metadata>*')");
        }
        Key {
            algo: c[0].to_string(),
            bin: c[1].to_string(),
            metadata: c.iter().skip(2).map(|x| x.to_string()).collect(),
        }
    }
}

fn is_base64_blob(s: &str) -> bool {
    let bytes = s.as_bytes();

    // This is intentionally a cheap OpenSSH-line sanity check, not a full decode
    // of the SSH wire-format public key blob.
    if bytes.is_empty() || bytes.len() % 4 == 1 {
        return false;
    }

    let mut padding_started = false;
    let mut padding_count = 0;

    for &b in bytes {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' => {
                if padding_started {
                    return false; // data after '=' is invalid
                }
            }
            b'=' => {
                padding_started = true;
                padding_count += 1;
                if padding_count > 2 {
                    return false;
                }
            }
            _ => return false,
        }
    }

    true
}

fn looks_like_ssh_key_algorithm(s: &str) -> bool {
    s.starts_with("ssh-")
        || s.starts_with("ecdsa-sha2-")
        || s.starts_with("sk-ssh-")
        || s.starts_with("sk-ecdsa-sha2-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashset_treats_comments_as_metadata() {
        let a = Key::from("ssh-rsa AAAA first");
        let b = Key::from("ssh-rsa AAAA second");
        let mut keys = HashSet::new();

        assert!(keys.insert(a));
        assert!(!keys.insert(b));
        assert_eq!(keys.len(), 1);
    }

    #[test]
    fn accepts_common_openssh_algorithms() {
        let ed25519 = Key::from("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIM key");
        let ecdsa = Key::from("ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTY key");

        assert_eq!(ed25519.algo, "ssh-ed25519");
        assert_eq!(ecdsa.algo, "ecdsa-sha2-nistp256");
    }

    #[test]
    #[should_panic(expected = "Invalid PubKey String")]
    fn rejects_non_ssh_key_line() {
        let _ = Key::from("not-a-key AAAA comment");
    }
}
