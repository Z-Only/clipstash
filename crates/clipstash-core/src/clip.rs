use crate::ContentType;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Clip {
    pub id: i64,
    pub content: String,
    pub content_type: ContentType,
    pub hash: String,
    pub byte_size: i64,
    pub created_at: String,
    pub is_favorite: bool,
    pub tags: Option<String>,
}

pub fn compute_hash(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_deterministic() {
        let h1 = compute_hash("hello");
        let h2 = compute_hash("hello");
        assert_eq!(h1, h2);
    }

    #[test]
    fn hash_differs_for_different_content() {
        assert_ne!(compute_hash("hello"), compute_hash("world"));
    }
}
