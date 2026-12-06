use crate::core::atomic_write::{atomic_write_checked, read_existing};
use crate::inventory::models::Inventory;
use crate::inventory::parser::{InventoryParser, ParseWarnings, VdfInventoryParser};
use std::path::Path;

static DEFAULT_PARSER: VdfInventoryParser = VdfInventoryParser;

pub struct InventoryLoader;

impl InventoryLoader {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Inventory, InventoryLoadError> {
        let content = std::fs::read_to_string(path).map_err(InventoryLoadError::Io)?;
        Self::parse_from_str(&content)
    }

    /// Loads an inventory, reporting items that were skipped instead of failing
    /// the whole file.
    pub fn load_with_warnings<P: AsRef<Path>>(
        path: P,
    ) -> Result<(Inventory, ParseWarnings), InventoryLoadError> {
        let content = std::fs::read_to_string(path).map_err(InventoryLoadError::Io)?;

        Self::parse_from_str_with_warnings(&content)
    }

    pub fn load_from_game_dir<P: AsRef<Path>>(
        game_dir: P,
    ) -> Result<Inventory, InventoryLoadError> {
        let inventory_path = game_dir.as_ref().join("csgo_gc").join("inventory.txt");
        Self::load(inventory_path)
    }

    pub fn load_from_game_dir_with_warnings<P: AsRef<Path>>(
        game_dir: P,
    ) -> Result<(Inventory, ParseWarnings), InventoryLoadError> {
        let inventory_path = game_dir.as_ref().join("csgo_gc").join("inventory.txt");
        Self::load_with_warnings(&inventory_path)
    }

    pub fn parse_from_str(content: &str) -> Result<Inventory, InventoryLoadError> {
        DEFAULT_PARSER
            .parse(content)
            .map_err(InventoryLoadError::Parse)
    }

    pub fn parse_from_str_with_warnings(
        content: &str,
    ) -> Result<(Inventory, ParseWarnings), InventoryLoadError> {
        DEFAULT_PARSER
            .parse_with_warnings(content)
            .map_err(InventoryLoadError::Parse)
    }

    pub fn save<P: AsRef<Path>>(inventory: &Inventory, path: P) -> Result<(), InventorySaveError> {
        let path = path.as_ref();
        let existing = read_existing(path).map_err(InventorySaveError::Io)?;
        if let Some(existing) = existing.as_deref() {
            Self::parse_from_str(existing).map_err(InventorySaveError::UnsafeDestination)?;
        }
        Self::save_against(inventory, path, existing.as_deref()).map(|_| ())
    }

    /// Saves against a snapshot that the caller loaded without warnings.
    pub fn save_if_unchanged(
        inventory: &Inventory,
        path: &Path,
        expected: &str,
    ) -> Result<String, InventorySaveError> {
        Self::save_against(inventory, path, Some(expected))
    }

    fn save_against(
        inventory: &Inventory,
        path: &Path,
        expected: Option<&str>,
    ) -> Result<String, InventorySaveError> {
        let content = DEFAULT_PARSER
            .serialize(inventory)
            .map_err(InventorySaveError::Serialize)?;
        atomic_write_checked(path, content.as_bytes(), expected).map_err(InventorySaveError::Io)?;
        Ok(content)
    }

    pub fn save_to_game_dir<P: AsRef<Path>>(
        inventory: &Inventory,
        game_dir: P,
    ) -> Result<(), InventorySaveError> {
        let inventory_path = game_dir.as_ref().join("csgo_gc").join("inventory.txt");
        Self::save(inventory, &inventory_path)
    }
}

#[derive(Debug)]
pub enum InventoryLoadError {
    Io(std::io::Error),
    Parse(Box<dyn std::error::Error + Send + Sync>),
}

impl std::fmt::Display for InventoryLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InventoryLoadError::Io(e) => write!(f, "IO Error: {}", e),
            InventoryLoadError::Parse(e) => write!(f, "Parse Error: {}", e),
        }
    }
}

impl std::error::Error for InventoryLoadError {}

#[derive(Debug)]
pub enum InventorySaveError {
    Io(std::io::Error),
    Serialize(Box<dyn std::error::Error + Send + Sync>),
    UnsafeDestination(InventoryLoadError),
}

impl std::fmt::Display for InventorySaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InventorySaveError::Io(e) => write!(f, "IO Error: {}", e),
            InventorySaveError::Serialize(e) => write!(f, "Serialize Error: {}", e),
            InventorySaveError::UnsafeDestination(e) => {
                write!(f, "Refusing to replace inventory.txt: {e}")
            }
        }
    }
}

impl std::error::Error for InventorySaveError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::atomic_write::test_support::TestDir;
    use std::{fs, io};

    #[test]
    fn partially_read_inventory_cannot_replace_its_source() {
        let dir = TestDir::new();
        let path = dir.path().join("inventory.txt");
        let original = r#""items" { "10" "wrong type" }"#;
        fs::write(&path, original).unwrap();

        let (partial, warnings) = InventoryLoader::load_with_warnings(&path).unwrap();
        assert!(partial.items.is_empty());
        assert!(!warnings.is_empty());
        assert!(matches!(
            InventoryLoader::load(&path),
            Err(InventoryLoadError::Parse(_))
        ));
        assert!(matches!(
            InventoryLoader::save(&partial, &path),
            Err(InventorySaveError::UnsafeDestination(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes());
    }

    #[test]
    fn failed_read_cannot_replace_an_existing_inventory() {
        let dir = TestDir::new();
        let path = dir.path().join("inventory.txt");
        let original = b"\"items\" {";
        fs::write(&path, original).unwrap();

        assert!(matches!(
            InventoryLoader::load_with_warnings(&path),
            Err(InventoryLoadError::Parse(_))
        ));
        assert!(matches!(
            InventoryLoader::save(&Inventory::default(), &path),
            Err(InventorySaveError::UnsafeDestination(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), original);

        fs::write(&path, [0xff]).unwrap();
        assert!(
            matches!(InventoryLoader::save(&Inventory::default(), &path), Err(InventorySaveError::Io(e)) if e.kind() == io::ErrorKind::InvalidData)
        );
        assert_eq!(fs::read(&path).unwrap(), [0xff]);
    }

    #[test]
    fn snapshot_save_returns_exact_committed_text_and_refuses_valid_external_changes() {
        let dir = TestDir::new();
        let path = dir.path().join("inventory.txt");
        let source = r#""items" {} "player_state" { "level" "42" }"#;
        let inventory = InventoryLoader::parse_from_str(source).unwrap();
        fs::write(&path, source).unwrap();
        let written = InventoryLoader::save_if_unchanged(&inventory, &path, source).unwrap();
        assert_eq!(fs::read(&path).unwrap(), written.as_bytes());

        let external = source.replace("42", "43");
        fs::write(&path, &external).unwrap();
        let error = InventoryLoader::save_if_unchanged(&inventory, &path, &written).unwrap_err();
        assert!(error.to_string().contains("changed on disk"));
        assert_eq!(fs::read(&path).unwrap(), external.as_bytes());
    }

    #[test]
    fn unrepresentable_text_cannot_corrupt_existing_inventory() {
        let dir = TestDir::new();
        let path = dir.path().join("inventory.txt");
        let source = r#""items" {}"#;
        fs::write(&path, source).unwrap();
        let mut inventory = InventoryLoader::parse_from_str(source).unwrap();
        inventory.passthrough.insert(
            "future_key".into(),
            crate::inventory::vdf::VdfValue::String("unescaped \"quote\"".into()),
        );
        assert!(matches!(
            InventoryLoader::save(&inventory, &path),
            Err(InventorySaveError::Serialize(_))
        ));
        assert_eq!(fs::read(&path).unwrap(), source.as_bytes());
    }

    #[test]
    fn clean_inventory_can_be_created_and_replaced() {
        let dir = TestDir::new();
        let path = dir.path().join("inventory.txt");
        let source = r#""items" {} "player_state" { "level" "42" }"#;
        let mut inventory = InventoryLoader::parse_from_str(source).unwrap();
        InventoryLoader::save(&inventory, &path).unwrap();
        inventory.passthrough.insert(
            "format_version".into(),
            crate::inventory::vdf::VdfValue::String("3".into()),
        );
        InventoryLoader::save(&inventory, &path).unwrap();
        assert_eq!(InventoryLoader::load(&path).unwrap(), inventory);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
