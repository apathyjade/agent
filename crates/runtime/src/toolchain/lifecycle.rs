#![allow(dead_code)]

use crate::toolchain::RuntimeType;

#[derive(Debug, Clone, PartialEq)]
pub enum VersionLifecycle {
    Latest,
    Lts { codename: String },
    Active,
    Maintenance { eol_date: Option<String> },
    Eol { eol_date: String },
}

impl VersionLifecycle {
    pub fn tag(&self) -> &'static str {
        match self {
            VersionLifecycle::Latest => "latest",
            VersionLifecycle::Lts { .. } => "lts",
            VersionLifecycle::Active => "active",
            VersionLifecycle::Maintenance { .. } => "maintenance",
            VersionLifecycle::Eol { .. } => "eol",
        }
    }
}

impl serde::Serialize for VersionLifecycle {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.tag())
    }
}

impl<'de> serde::Deserialize<'de> for VersionLifecycle {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let tag = String::deserialize(deserializer)?;
        match tag.as_str() {
            "latest" => Ok(VersionLifecycle::Latest),
            "lts" => Ok(VersionLifecycle::Lts {
                codename: String::new(),
            }),
            "active" => Ok(VersionLifecycle::Active),
            "maintenance" => Ok(VersionLifecycle::Maintenance { eol_date: None }),
            "eol" => Ok(VersionLifecycle::Eol {
                eol_date: String::new(),
            }),
            other => Err(serde::de::Error::unknown_variant(
                other,
                &["latest", "lts", "active", "maintenance", "eol"],
            )),
        }
    }
}

impl VersionLifecycle {
    pub fn label(&self) -> &'static str {
        match self {
            VersionLifecycle::Latest => "最新",
            VersionLifecycle::Lts { .. } => "LTS",
            VersionLifecycle::Active => "活跃",
            VersionLifecycle::Maintenance { .. } => "维护期",
            VersionLifecycle::Eol { .. } => "已停止支持",
        }
    }

    pub fn emoji(&self) -> &'static str {
        match self {
            VersionLifecycle::Latest => "🆕",
            VersionLifecycle::Lts { .. } => "✅",
            VersionLifecycle::Active => "🟢",
            VersionLifecycle::Maintenance { .. } => "🟡",
            VersionLifecycle::Eol { .. } => "🔴",
        }
    }

    pub fn color_class(&self) -> &'static str {
        match self {
            VersionLifecycle::Latest => "text-green-600",
            VersionLifecycle::Lts { .. } => "text-blue-600",
            VersionLifecycle::Active => "text-green-500",
            VersionLifecycle::Maintenance { .. } => "text-yellow-600",
            VersionLifecycle::Eol { .. } => "text-red-600",
        }
    }
}

const NODE_LTS_CODENAMES: &[(u64, &str, &str)] = &[
    (22, "Jod", "2027-04-30"),
    (20, "Iron", "2026-04-30"),
    (18, "Hydrogen", "2025-04-30"),
    (16, "Gallium", "2024-09-11"),
    (14, "Fermium", "2023-04-30"),
    (12, "Erbium", "2022-04-30"),
    (10, "Dubnium", "2021-04-30"),
];

const NODE_EOL_MAINTENANCE: &[(u64, &str)] =
    &[(18, "2025-04-30"), (20, "2026-04-30"), (22, "2027-04-30")];

pub fn node_lifecycle(version: &str, lts_codename: Option<&str>) -> VersionLifecycle {
    let parts: Vec<u64> = version.split('.').filter_map(|s| s.parse().ok()).collect();
    let major = parts.first().copied().unwrap_or(0);
    let latest_lts_major = NODE_LTS_CODENAMES.first().map(|(m, _, _)| *m).unwrap_or(0);

    if let Some(codename) = lts_codename {
        if major == latest_lts_major {
            return VersionLifecycle::Lts {
                codename: codename.to_string(),
            };
        }

        for &(eol_major, eol_date) in NODE_EOL_MAINTENANCE {
            if major == eol_major {
                if major < latest_lts_major - 2 {
                    return VersionLifecycle::Eol {
                        eol_date: eol_date.to_string(),
                    };
                }
                return VersionLifecycle::Maintenance {
                    eol_date: Some(eol_date.to_string()),
                };
            }
        }

        if major < latest_lts_major - 2 {
            return VersionLifecycle::Eol {
                eol_date: "已结束".to_string(),
            };
        }

        return VersionLifecycle::Lts {
            codename: codename.to_string(),
        };
    }

    if major % 2 == 0 {
        VersionLifecycle::Active
    } else {
        VersionLifecycle::Eol {
            eol_date: "已结束".to_string(),
        }
    }
}

const PYTHON_EOL_DATES: &[(u64, &str)] = &[
    (7, "2023-06-27"),
    (8, "2024-10-07"),
    (9, "2025-10-05"),
    (10, "2026-10-04"),
    (11, "2027-10-24"),
    (12, "2028-10-02"),
    (13, "2029-10-01"),
];

const PYTHON_MAINTENANCE_START: &[(u64, &str)] = &[
    (10, "2025-04-07"),
    (11, "2025-04-24"),
    (12, "2026-04-02"),
    (13, "2027-04-01"),
];

pub fn python_lifecycle(version: &str) -> VersionLifecycle {
    let parts: Vec<u64> = version.split('.').filter_map(|s| s.parse().ok()).collect();
    let minor = parts.get(1).copied().unwrap_or(0);

    let latest_minor = 13;
    if minor == latest_minor {
        return VersionLifecycle::Latest;
    }

    for &(eol_minor, eol_date) in PYTHON_EOL_DATES {
        if minor == eol_minor {
            return VersionLifecycle::Eol {
                eol_date: eol_date.to_string(),
            };
        }
    }

    for &(maint_minor, _) in PYTHON_MAINTENANCE_START {
        if minor == maint_minor {
            return VersionLifecycle::Maintenance {
                eol_date: PYTHON_EOL_DATES
                    .iter()
                    .find(|(m, _)| *m == minor)
                    .map(|(_, d)| d.to_string()),
            };
        }
    }

    VersionLifecycle::Active
}

const GO_SUPPORTED_MAJORS: &[(u64, u64)] = &[(1, 24), (1, 23), (1, 22)];

const GO_EOL_DATES: &[(u64, u64, &str)] = &[
    (1, 21, "2024-08-13"),
    (1, 20, "2024-02-06"),
    (1, 19, "2023-09-06"),
    (1, 18, "2023-02-01"),
];

pub fn go_lifecycle(version: &str) -> VersionLifecycle {
    let parts: Vec<u64> = version.split('.').filter_map(|s| s.parse().ok()).collect();
    if parts.len() < 2 {
        return VersionLifecycle::Active;
    }
    let major = parts[0];
    let minor = parts[1];

    let latest = GO_SUPPORTED_MAJORS.first().copied();
    if let Some((lmaj, lmin)) = latest {
        if major == lmaj && minor == lmin {
            return VersionLifecycle::Latest;
        }
    }

    let is_supported = GO_SUPPORTED_MAJORS
        .iter()
        .any(|(maj, min)| *maj == major && *min == minor);

    for &(eol_maj, eol_min, eol_date) in GO_EOL_DATES {
        if eol_maj == major && eol_min == minor {
            return VersionLifecycle::Eol {
                eol_date: eol_date.to_string(),
            };
        }
    }

    if is_supported {
        VersionLifecycle::Active
    } else {
        VersionLifecycle::Eol {
            eol_date: "未知".to_string(),
        }
    }
}

pub fn rust_lifecycle(version: &str) -> VersionLifecycle {
    match version {
        "stable" | "nightly" => VersionLifecycle::Active,
        v if v.starts_with("1.85") || v.starts_with("1.84") => VersionLifecycle::Active,
        v if v.starts_with("1.83") || v.starts_with("1.82") => {
            VersionLifecycle::Maintenance { eol_date: None }
        }
        _ => VersionLifecycle::Active,
    }
}

pub fn java_lifecycle(version: &str) -> VersionLifecycle {
    let major = version.split('.').next().unwrap_or("");
    match major {
        "21" | "17" | "11" | "8" => VersionLifecycle::Lts {
            codename: format!("JDK {}", major),
        },
        "23" => VersionLifecycle::Latest,
        _ => VersionLifecycle::Active,
    }
}

pub fn deno_lifecycle(_version: &str) -> VersionLifecycle {
    VersionLifecycle::Active
}

pub fn bun_lifecycle(_version: &str) -> VersionLifecycle {
    VersionLifecycle::Active
}

pub fn ruby_lifecycle(version: &str) -> VersionLifecycle {
    let parts: Vec<u64> = version.split('.').filter_map(|s| s.parse().ok()).collect();
    let minor = parts.get(1).copied().unwrap_or(0);
    match minor {
        4 | 3 => VersionLifecycle::Active,
        2 => VersionLifecycle::Maintenance {
            eol_date: Some("2026-03-31".into()),
        },
        1 => VersionLifecycle::Maintenance {
            eol_date: Some("2025-03-31".into()),
        },
        _ if minor < 1 => VersionLifecycle::Eol {
            eol_date: "已结束".into(),
        },
        _ => VersionLifecycle::Active,
    }
}

pub fn for_runtime(rt: &RuntimeType, version: &str, lts: Option<&str>) -> VersionLifecycle {
    match rt {
        RuntimeType::Node => node_lifecycle(version, lts),
        RuntimeType::Python => python_lifecycle(version),
        RuntimeType::Go => go_lifecycle(version),
        RuntimeType::Rust => rust_lifecycle(version),
        RuntimeType::Java => java_lifecycle(version),
        RuntimeType::Deno => deno_lifecycle(version),
        RuntimeType::Bun => bun_lifecycle(version),
        RuntimeType::Ruby => ruby_lifecycle(version),
        RuntimeType::Docker | RuntimeType::Uv => VersionLifecycle::Active,
    }
}
