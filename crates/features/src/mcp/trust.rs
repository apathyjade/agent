use sha2::{Digest, Sha256};

use crate::mcp::config::McpServerConfig;

pub fn server_hash_for(command: &str, args: &[String]) -> String {
    let joined = if args.is_empty() {
        command.to_string()
    } else {
        format!("{command} {}", args.join(" "))
    };
    let digest = Sha256::digest(joined.trim().as_bytes());
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

pub fn server_hash(config: &McpServerConfig) -> String {
    server_hash_for(&config.command, &config.args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_matches_prd_example_and_is_stable() {
        let args = vec!["-y".to_string(), "@anthropic/mcp-server-github".to_string()];
        let expected = "bde5597e2cda72bd191bf0d9a149c84308254534c2efba00ecd464621a1e27d3";
        assert_eq!(server_hash_for("npx", &args), expected);
        assert_eq!(server_hash_for("npx", &args), expected);
    }

    #[test]
    fn hash_changes_when_args_change() {
        let a = server_hash_for("npx", &["-y".to_string(), "pkg-a".to_string()]);
        let b = server_hash_for("npx", &["-y".to_string(), "pkg-b".to_string()]);
        assert_ne!(a, b);
    }
}
