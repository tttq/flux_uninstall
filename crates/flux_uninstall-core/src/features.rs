//! Feature tiers.
//!
//! The original application ships as a *Free* build with a paid *Pro* tier. The
//! feature split observed in the binary is:
//!
//! | Capability                                   | Free | Pro |
//! |----------------------------------------------|------|-----|
//! | List installed programs, run their uninstaller | yes  | yes |
//! | Force removal of an entry + its files          | yes  | yes |
//! | Remove a registry entry only                   | yes  | yes |
//! | Batch force removal / batch remove entries     | no   | yes |
//! | Real-time installation monitor                  | no   | yes |
//! | Thorough and complete removal (deep scan)      | limited | yes |
//! | Start-up programs management                    | no   | yes |
//! | Export to HTML                                  | yes  | yes |
//!
//! This module models that split explicitly so the UI can grey out the same
//! affordances, and so the Pro code paths are actually exercised in tests.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// A single gated capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Feature {
    /// Run the vendor's uninstaller.
    RunUninstaller,
    /// Remove the program's uninstall registry entry.
    RemoveEntry,
    /// Deep scan for leftover files, folders and registry items.
    ThoroughRemoval,
    /// Batch force removal of several programs at once.
    BatchForceRemoval,
    /// Batch removal of several registry entries at once.
    BatchRemoveEntries,
    /// Real-time monitoring of installations.
    InstallationMonitor,
    /// Management of start-up programs.
    StartupManagement,
    /// Export the program list to an HTML report.
    HtmlExport,
    /// Open the program's page in the Microsoft Store.
    OpenInStore,
}

impl Feature {
    /// Stable identifier used in configuration files and licence payloads.
    pub fn id(self) -> &'static str {
        match self {
            Feature::RunUninstaller => "run_uninstaller",
            Feature::RemoveEntry => "remove_entry",
            Feature::ThoroughRemoval => "thorough_removal",
            Feature::BatchForceRemoval => "batch_force_removal",
            Feature::BatchRemoveEntries => "batch_remove_entries",
            Feature::InstallationMonitor => "installation_monitor",
            Feature::StartupManagement => "startup_management",
            Feature::HtmlExport => "html_export",
            Feature::OpenInStore => "open_in_store",
        }
    }

    /// Parse a feature from its stable identifier.
    pub fn from_id(id: &str) -> Option<Feature> {
        Some(match id {
            "run_uninstaller" => Feature::RunUninstaller,
            "remove_entry" => Feature::RemoveEntry,
            "thorough_removal" => Feature::ThoroughRemoval,
            "batch_force_removal" => Feature::BatchForceRemoval,
            "batch_remove_entries" => Feature::BatchRemoveEntries,
            "installation_monitor" => Feature::InstallationMonitor,
            "startup_management" => Feature::StartupManagement,
            "html_export" => Feature::HtmlExport,
            "open_in_store" => Feature::OpenInStore,
            _ => return None,
        })
    }

    /// Every feature the application knows about.
    pub fn all() -> &'static [Feature] {
        &[
            Feature::RunUninstaller,
            Feature::RemoveEntry,
            Feature::ThoroughRemoval,
            Feature::BatchForceRemoval,
            Feature::BatchRemoveEntries,
            Feature::InstallationMonitor,
            Feature::StartupManagement,
            Feature::HtmlExport,
            Feature::OpenInStore,
        ]
    }
}

/// The tier a licence grants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tier {
    /// The free build.
    Free,
    /// The paid build.
    Pro,
}

impl Tier {
    /// Stable identifier.
    pub fn id(self) -> &'static str {
        match self {
            Tier::Free => "free",
            Tier::Pro => "pro",
        }
    }

    /// The features this tier unlocks.
    pub fn features(self) -> BTreeSet<Feature> {
        match self {
            Tier::Free => [
                Feature::RunUninstaller,
                Feature::RemoveEntry,
                Feature::HtmlExport,
                Feature::OpenInStore,
            ]
            .into_iter()
            .collect(),
            Tier::Pro => Feature::all().iter().copied().collect(),
        }
    }
}

/// The resolved entitlement of the running application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entitlement {
    tier: Tier,
    granted: BTreeSet<Feature>,
    licensee: Option<String>,
}

impl Entitlement {
    /// Build an entitlement for `tier`.
    pub fn new(tier: Tier) -> Self {
        Self {
            tier,
            granted: tier.features(),
            licensee: None,
        }
    }

    /// Build a custom entitlement.
    pub fn custom(
        tier: Tier,
        granted: impl IntoIterator<Item = Feature>,
        licensee: Option<String>,
    ) -> Self {
        Self {
            tier,
            granted: granted.into_iter().collect(),
            licensee,
        }
    }

    /// The tier this entitlement represents.
    pub fn tier(&self) -> Tier {
        self.tier
    }

    /// The licensee name, if a licence was redeemed.
    pub fn licensee(&self) -> Option<&str> {
        self.licensee.as_deref()
    }

    /// Whether `feature` is available.
    pub fn allows(&self, feature: Feature) -> bool {
        self.granted.contains(&feature)
    }

    /// All granted features.
    pub fn granted(&self) -> &BTreeSet<Feature> {
        &self.granted
    }

    /// The features that are *not* available — used to render the upgrade panel.
    pub fn locked(&self) -> Vec<Feature> {
        Feature::all()
            .iter()
            .copied()
            .filter(|f| !self.allows(*f))
            .collect()
    }

    /// Whether the Pro panel should be shown at all.
    pub fn needs_upgrade(&self) -> bool {
        self.tier != Tier::Pro
    }
}

impl Default for Entitlement {
    fn default() -> Self {
        // Every build of this rewrite ships fully unlocked.
        Entitlement::new(Tier::Pro)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_tier_locks_the_pro_features() {
        let free = Entitlement::new(Tier::Free);
        assert!(free.allows(Feature::RunUninstaller));
        assert!(!free.allows(Feature::BatchForceRemoval));
        assert!(!free.allows(Feature::InstallationMonitor));
        assert!(!free.allows(Feature::StartupManagement));
        assert!(free.needs_upgrade());
    }

    #[test]
    fn pro_tier_unlocks_everything() {
        let pro = Entitlement::new(Tier::Pro);
        for f in Feature::all() {
            assert!(pro.allows(*f), "{f:?} should be granted");
        }
        assert!(pro.locked().is_empty());
        assert!(!pro.needs_upgrade());
    }

    #[test]
    fn feature_ids_round_trip() {
        for f in Feature::all() {
            assert_eq!(Feature::from_id(f.id()), Some(*f));
        }
    }
}
