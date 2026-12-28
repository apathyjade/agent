use std::cmp::Ordering;

use semver::Version;

use super::registry::RuntimeVersion;

pub fn compare_version_desc(a: &str, b: &str) -> Ordering {
    let a_parts: Vec<u64> = a.split('.').filter_map(|s| s.parse().ok()).collect();
    let b_parts: Vec<u64> = b.split('.').filter_map(|s| s.parse().ok()).collect();
    for (av, bv) in a_parts.iter().zip(b_parts.iter()) {
        if av != bv {
            return bv.cmp(av);
        }
    }
    b_parts.len().cmp(&a_parts.len())
}

pub fn sort_versions_desc(versions: &mut [RuntimeVersion]) {
    versions.sort_by(|a, b| compare_version_desc(&a.version, &b.version));
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    match (Version::parse(a), Version::parse(b)) {
        (Ok(va), Ok(vb)) => va.cmp(&vb),
        _ => a.cmp(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolchain::RuntimeType;

    fn version(value: &str) -> RuntimeVersion {
        RuntimeVersion {
            runtime_type: RuntimeType::Node,
            version: value.to_string(),
            display_name: value.to_string(),
            url: String::new(),
            lts: None,
            is_stable: true,
            release_date: None,
            file_size: None,
        }
    }

    #[test]
    fn sort_orders_versions_descending() {
        let mut versions = vec![version("20.9.0"), version("20.18.3"), version("18.20.7")];
        sort_versions_desc(&mut versions);
        let ordered: Vec<&str> = versions.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(ordered, vec!["20.18.3", "20.9.0", "18.20.7"]);
    }

    #[test]
    fn sort_handles_different_component_counts() {
        let mut versions = vec![version("20.18"), version("20.18.0"), version("20.9")];
        sort_versions_desc(&mut versions);
        let ordered: Vec<&str> = versions.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(ordered, vec!["20.18.0", "20.18", "20.9"]);
    }

    #[test]
    fn sort_ignores_non_numeric_components() {
        let mut versions = vec![version("1.2.0-beta"), version("1.2.1")];
        sort_versions_desc(&mut versions);
        let ordered: Vec<&str> = versions.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(ordered, vec!["1.2.1", "1.2.0-beta"]);
    }

    #[test]
    fn compare_versions_prefers_semver_then_falls_back() {
        assert_eq!(compare_versions("20.18.3", "20.9.0"), Ordering::Greater);
        assert_eq!(compare_versions("nightly", "stable"), Ordering::Less);
    }
}
