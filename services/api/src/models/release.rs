use laravel::model::model;
use laravel::time::{Dates, Timestamp};

#[model(table = "releases")]
pub struct Release {
    pub id: u64,
    pub app: String,
    pub platform: String,
    pub channel: String,
    pub version: String,
    #[default]
    pub min_native: u32,
    pub sha256: String,
    pub size: u64,
    #[default]
    pub mandatory: bool,
    pub notes: Option<String>,
    pub published_by: Option<String>,
    pub published_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Release {
    pub fn published_at_iso(&self) -> String {
        self.published_at.format("%Y-%m-%dT%H:%M:%SZ")
    }

    /// Present a release the way the admin contract documents it.
    pub fn present(&self, artifacts_base: &str) -> serde_json::Value {
        serde_json::json!({
            "id": self.id,
            "app": self.app,
            "platform": self.platform,
            "channel": self.channel,
            "version": self.version,
            "minNative": self.min_native,
            "sha256": self.sha256,
            "size": self.size,
            "mandatory": self.mandatory,
            "notes": self.notes,
            "publishedBy": self.published_by,
            "url": format!("{}/artifacts/{}", artifacts_base.trim_end_matches('/'), self.sha256),
            "publishedAt": self.published_at_iso(),
        })
    }
}

/// `1.10.0` must beat `1.9.0`, which string ordering gets wrong.
pub fn compare_versions(left: &str, right: &str) -> std::cmp::Ordering {
    let parts = |value: &str| -> Vec<u64> {
        value
            .split('.')
            .map(|piece| piece.parse::<u64>().unwrap_or(0))
            .collect()
    };

    parts(left).cmp(&parts(right))
}

#[cfg(test)]
mod tests {
    use super::compare_versions;
    use std::cmp::Ordering;

    #[test]
    fn versions_compare_numerically_per_segment() {
        assert_eq!(compare_versions("1.10.0", "1.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("2.0.0", "1.99.99"), Ordering::Greater);
        assert_eq!(compare_versions("1.2.0", "1.2.0"), Ordering::Equal);
        assert_eq!(compare_versions("1.1.9", "1.2.0"), Ordering::Less);
    }

    #[test]
    fn a_malformed_segment_counts_as_zero_instead_of_panicking() {
        assert_eq!(compare_versions("1.x.0", "1.0.0"), Ordering::Equal);
    }
}
