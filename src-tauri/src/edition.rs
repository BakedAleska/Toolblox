//! Which of the apps built from this codebase this is.
//!
//! A Tauri config overlay (`tauri.sparrow.conf.json` or `tauri.canary.conf.json`) selects the
//! edition: it sets the app's identity and turns on the matching Cargo feature. Without a feature,
//! the app is Toolblox. The name also names the data folder. Canary shares Toolblox's accounts,
//! sessions, settings, and theme through [`STORE`]; Sparrow shares nothing.

#[cfg(all(feature = "sparrow", feature = "canary"))]
compile_error!("The sparrow and canary features select different editions. Is only one turned on?");

/// The app's name as a string literal, for use inside `concat!`.
#[cfg(not(any(feature = "sparrow", feature = "canary")))]
macro_rules! app_name {
    () => {
        "Toolblox"
    };
}
/// The app's name as a string literal, for use inside `concat!`.
#[cfg(feature = "sparrow")]
macro_rules! app_name {
    () => {
        "Toolblox Sparrow"
    };
}
/// The app's name as a string literal, for use inside `concat!`.
#[cfg(feature = "canary")]
macro_rules! app_name {
    () => {
        "Toolblox Canary"
    };
}

/// The app's name. Matches `productName` in the Tauri config.
pub const NAME: &str = app_name!();

/// Names the folder of the accounts, settings, and theme, and the credential store service.
/// Canary uses Toolblox's, so both show the same accounts.
pub const STORE: &str = if cfg!(feature = "sparrow") {
    NAME
} else {
    "Toolblox"
};

/// Identifies the edition to the interface.
pub const ID: &str = if cfg!(feature = "sparrow") {
    "sparrow"
} else if cfg!(feature = "canary") {
    "canary"
} else {
    "toolblox"
};

/// Update channel a release manifest must name. Canary has no manifest and never updates.
#[cfg_attr(debug_assertions, allow(dead_code))]
pub const CHANNEL: &str = if cfg!(feature = "sparrow") {
    "sparrow"
} else if cfg!(feature = "canary") {
    "canary"
} else {
    "stable"
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// Installed editions stay separate only while their identities differ, and an overlay that
    /// selects the wrong feature would open another edition's data. Sparrow must never open the
    /// store that holds accounts.
    #[test]
    fn overlays_match_their_edition_and_share_no_identity() {
        let parse = |text| serde_json::from_str::<serde_json::Value>(text).unwrap();
        let base = parse(include_str!("../tauri.conf.json"));
        let sparrow = parse(include_str!("../tauri.sparrow.conf.json"));
        let canary = parse(include_str!("../tauri.canary.conf.json"));

        assert_eq!(base["productName"], "Toolblox");
        assert_eq!(base["identifier"], "com.bakedaleska.toolblox");
        assert!(base["mainBinaryName"].is_null());
        assert!(base["build"]["features"].is_null());
        for (config, id, name) in [
            (&sparrow, "sparrow", "Toolblox Sparrow"),
            (&canary, "canary", "Toolblox Canary"),
        ] {
            assert_eq!(config["productName"], name);
            assert_eq!(
                config["identifier"],
                format!("com.bakedaleska.toolblox.{id}")
            );
            assert_eq!(config["mainBinaryName"], format!("toolblox-{id}"));
            assert_eq!(config["build"]["features"], serde_json::json!([id]));
            for command in ["beforeBuildCommand", "beforeDevCommand"] {
                let command = config["build"][command].as_str().unwrap();
                assert!(command.ends_with(&format!("-- --mode {id}")), "{command}");
            }
            assert!(config["app"].is_null());
            assert!(config["plugins"].is_null());
        }
        assert_eq!(canary["bundle"]["createUpdaterArtifacts"], false);

        let own = match ID {
            "sparrow" => &sparrow,
            "canary" => &canary,
            _ => &base,
        };
        assert_eq!(own["productName"], NAME);
        assert_eq!(STORE == "Toolblox", ID != "sparrow");

        for field in ["productName", "identifier", "mainBinaryName"] {
            let values: BTreeSet<_> = [&base, &sparrow, &canary]
                .map(|config| config[field].to_string())
                .into();
            assert_eq!(values.len(), 3, "{field}");
        }
        for index in 0..5 {
            let icons: BTreeSet<_> = [&base, &sparrow, &canary]
                .map(|config| config["bundle"]["icon"][index].to_string())
                .into();
            assert_eq!(icons.len(), 3);
        }
    }
}
