//! Manifest <-> `metadata()` consistency for the fixture hosted tools
//! (epic heylid/lid-system-docs#285 TW9, sub-issue #296).
//!
//! The frozen invariant: the manifest integration `name` == the
//! component's `metadata().slug` == the bridge path segment
//! (`POST /extension-tools/<integration>/mcp`), and every manifest tool
//! declaration equals the component's metadata tool of the same name in
//! `description`, `input_schema`, `output_schema` and `credential_slot`,
//! with each slot naming a credential slot of the integration and every
//! declared tool/schema/name inside the lid-sessions caps lid-profiles
//! enforces (name <= 128 chars of `[A-Za-z0-9_-]`, description <= 2048
//! bytes, schema <= 16 KiB serialized).
//!
//! This library is the pure comparison; the binary in `main.rs` loads the
//! built wasm component, extracts `metadata()`, reads the manifest, and
//! fails loudly (non-zero exit, every drift named) on any mismatch.
//! `scripts/check-consistency.sh` is the command CI runs.

use std::collections::BTreeSet;

use serde_json::Value;

pub const MAX_TOOL_NAME_CHARS: usize = 128;
pub const MAX_TOOL_DESCRIPTION_BYTES: usize = 2048;
pub const MAX_TOOL_SCHEMA_BYTES: usize = 16 * 1024;

/// Canonicalize a JSON value for equality: numbers that are integral
/// floats (YAML may parse `32` either way) become integers, recursively.
/// Object key order is irrelevant (`serde_json::Map` equality is by
/// content), as is whitespace — the comparison is semantic, so a YAML
/// manifest and a `json!` guest declaration compare by value.
pub fn normalize(value: &Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 => {
                Value::Number((f as i64).into())
            }
            _ => value.clone(),
        },
        Value::Array(items) => Value::Array(items.iter().map(normalize).collect()),
        Value::Object(map) => {
            Value::Object(map.iter().map(|(k, v)| (k.clone(), normalize(v))).collect())
        }
        other => other.clone(),
    }
}

fn field<'a>(obj: &'a Value, name: &str) -> Option<&'a Value> {
    obj.as_object()?.get(name)
}

/// An absent field and an explicit `null` are the same declaration
/// (lid-extensions' metadata validation tolerates both).
fn present<'a>(obj: &'a Value, name: &str) -> Option<&'a Value> {
    field(obj, name).filter(|v| !v.is_null())
}

fn check_tool_caps(where_: &str, tool: &Value, errors: &mut Vec<String>) {
    if let Some(name) = field(tool, "name").and_then(Value::as_str)
        && (name.is_empty()
            || name.chars().count() > MAX_TOOL_NAME_CHARS
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'))
    {
        errors.push(format!(
            "{where_}: name {name:?} is not 1..={MAX_TOOL_NAME_CHARS} chars of [A-Za-z0-9_-]"
        ));
    }
    if let Some(description) = field(tool, "description").and_then(Value::as_str)
        && description.len() > MAX_TOOL_DESCRIPTION_BYTES
    {
        errors.push(format!(
            "{where_}: description is {} bytes; the limit is {MAX_TOOL_DESCRIPTION_BYTES}",
            description.len()
        ));
    }
    for schema_name in ["input_schema", "output_schema"] {
        if let Some(schema) = present(tool, schema_name) {
            let bytes = serde_json::to_string(schema).map_or(usize::MAX, |s| s.len());
            if bytes > MAX_TOOL_SCHEMA_BYTES {
                errors.push(format!(
                    "{where_}: {schema_name} is {bytes} bytes serialized; the limit is {MAX_TOOL_SCHEMA_BYTES}"
                ));
            }
            if schema.as_object().is_none() {
                errors.push(format!(
                    "{where_}: {schema_name} must be a JSON Schema object"
                ));
            }
        }
    }
}

fn by_name<'a>(
    tools: &'a [Value],
    source: &str,
    errors: &mut Vec<String>,
) -> std::collections::BTreeMap<String, &'a Value> {
    let mut map = std::collections::BTreeMap::new();
    for tool in tools {
        let name = field(tool, "name").and_then(Value::as_str).unwrap_or("");
        check_tool_caps(&format!("{source} tool {name:?}"), tool, errors);
        if map.insert(name.to_string(), tool).is_some() {
            errors.push(format!("{source} lists tool {name:?} twice"));
        }
    }
    map
}

/// Compare one manifest integration value (the parsed
/// `integrations/fixture.yaml`) against one `metadata()` value (parsed
/// JSON text from the built component). `expected_slug` is the one name
/// all three contracts agree on. Returns every drift found, named, so a
/// failure says exactly what moved.
pub fn compare(manifest: &Value, metadata: &Value, expected_slug: &str) -> Result<(), String> {
    let mut errors: Vec<String> = Vec::new();

    let integration = field(manifest, "name").and_then(Value::as_str);
    if integration != Some(expected_slug) {
        errors.push(format!(
            "slug drift: manifest integration name {integration:?} != {expected_slug:?} (the bridge path segment)"
        ));
    }
    let slug = field(metadata, "slug").and_then(Value::as_str);
    if slug != Some(expected_slug) {
        errors.push(format!(
            "slug drift: metadata slug {slug:?} != {expected_slug:?} (manifest integration name / bridge path segment)"
        ));
    }

    let slots: BTreeSet<String> = match field(manifest, "credentials") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|s| field(s, "name").and_then(Value::as_str).map(str::to_string))
            .collect(),
        _ => BTreeSet::new(),
    };
    if slots.is_empty() {
        errors.push("manifest declares no credential slots".to_string());
    }

    let manifest_tools = field(manifest, "tools").and_then(Value::as_array);
    let metadata_tools = field(metadata, "tools").and_then(Value::as_array);
    let (Some(manifest_tools), Some(metadata_tools)) = (manifest_tools, metadata_tools) else {
        errors.push("manifest or metadata has no tools list".to_string());
        return Err(errors.join("\n"));
    };
    if manifest_tools.is_empty() || metadata_tools.is_empty() {
        errors.push("manifest and metadata must both list tools".to_string());
    }
    if manifest_tools.len() != metadata_tools.len() {
        errors.push(format!(
            "tool count drift: manifest lists {} tools, metadata lists {}",
            manifest_tools.len(),
            metadata_tools.len()
        ));
    }

    let manifest_by_name = by_name(manifest_tools, "manifest", &mut errors);
    let metadata_by_name = by_name(metadata_tools, "metadata", &mut errors);

    for name in manifest_by_name.keys() {
        if !metadata_by_name.contains_key(name) {
            errors.push(format!(
                "tool drift: manifest tool {name:?} is not in metadata()"
            ));
        }
    }
    for name in metadata_by_name.keys() {
        if !manifest_by_name.contains_key(name) {
            errors.push(format!(
                "tool drift: metadata() tool {name:?} is not in the manifest"
            ));
        }
    }

    for (name, manifest_tool) in &manifest_by_name {
        let Some(metadata_tool) = metadata_by_name.get(name) else {
            continue;
        };
        let where_ = format!("tool {name:?}");
        for key in [
            "description",
            "input_schema",
            "output_schema",
            "credential_slot",
        ] {
            let want = normalize(&present(manifest_tool, key).cloned().unwrap_or(Value::Null));
            let got = normalize(&present(metadata_tool, key).cloned().unwrap_or(Value::Null));
            if want != got {
                errors.push(format!(
                    "{where_}: {key} drift: manifest {want} != metadata {got}"
                ));
            }
        }
        if let Some(slot) = field(manifest_tool, "credential_slot").and_then(Value::as_str) {
            if !slots.contains(slot) {
                errors.push(format!(
                    "{where_}: credential_slot {slot:?} is not a credential slot of the integration {slots:?}"
                ));
            }
        } else {
            errors.push(format!("{where_}: manifest tool has no credential_slot"));
        }
        if field(metadata_tool, "credential_slot").is_none() {
            errors.push(format!("{where_}: metadata() tool has no credential_slot"));
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Every manifest tool's `component` field must name an existing crate
/// directory inside the repository (the form a credential type's built-in
/// `path` takes). Checked against the filesystem by the binary.
pub fn component_dirs(manifest: &Value) -> Vec<String> {
    field(manifest, "tools")
        .and_then(Value::as_array)
        .map(|tools| {
            tools
                .iter()
                .filter_map(|t| {
                    field(t, "component")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn repo_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn manifest() -> Value {
        let text = std::fs::read_to_string(repo_root().join("integrations/fixture.yaml")).unwrap();
        serde_yaml_ng::from_str(&text).unwrap()
    }

    fn metadata() -> Value {
        serde_json::from_str(&fixture::metadata_json()).unwrap()
    }

    #[test]
    fn real_manifest_matches_guest_metadata() {
        compare(&manifest(), &metadata(), "fixture").unwrap();
    }

    #[test]
    fn drift_fails_loudly_and_names_the_field() {
        // Renamed tool in metadata.
        let mut drifted = metadata();
        drifted["tools"][0]["name"] = json!("provider_status2");
        let err = compare(&manifest(), &drifted, "fixture").unwrap_err();
        assert!(err.contains("provider_status"), "{err}");

        // Changed description.
        let mut drifted = metadata();
        drifted["tools"][1]["description"] = json!("Something else entirely.");
        let err = compare(&manifest(), &drifted, "fixture").unwrap_err();
        assert!(
            err.contains("workspace_lookup") && err.contains("description"),
            "{err}"
        );

        // Changed input schema (the validated segment pattern).
        let mut drifted = metadata();
        drifted["tools"][1]["input_schema"]["properties"]["workspace"]["pattern"] =
            json!("^[a-z]+$");
        let err = compare(&manifest(), &drifted, "fixture").unwrap_err();
        assert!(err.contains("input_schema"), "{err}");

        // Dropped output schema.
        let mut drifted = metadata();
        drifted["tools"][0]
            .as_object_mut()
            .unwrap()
            .remove("output_schema");
        let err = compare(&manifest(), &drifted, "fixture").unwrap_err();
        assert!(err.contains("output_schema"), "{err}");

        // Wrong slot, and a slot the integration does not declare.
        let mut drifted = metadata();
        drifted["tools"][0]["credential_slot"] = json!("api_token");
        let err = compare(&manifest(), &drifted, "fixture").unwrap_err();
        assert!(err.contains("credential_slot"), "{err}");

        let mut drifted = manifest();
        drifted["tools"][0]["credential_slot"] = json!("nope");
        let err = compare(&drifted, &metadata(), "fixture").unwrap_err();
        assert!(err.contains("nope"), "{err}");

        // Slug drift in either direction.
        let mut drifted = metadata();
        drifted["slug"] = json!("greet2");
        let err = compare(&manifest(), &drifted, "fixture").unwrap_err();
        assert!(err.contains("slug drift"), "{err}");
    }
}
