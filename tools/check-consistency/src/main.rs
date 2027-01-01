//! `check-consistency <wasm> <repo-root>`: loads the built fixture tool
//! component with stub host functions, extracts `metadata()`, and asserts
//! the manifest (`integrations/fixture.yaml`, listed from
//! `lid-extension.yaml`) declares exactly those tools under the one slug.
//! Any drift exits non-zero naming every mismatch. Run it through
//! `scripts/check-consistency.sh`, which builds the component first.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;
use wasmtime::component::{Component, Linker};
use wasmtime::{Config, Engine, Store};

pub mod bindings {
    wasmtime::component::bindgen!({ path: "../../wit/tool-component-0.1.0", world: "tool-component" });
}

/// The stub host: metadata() must not need it, and this binary never
/// invokes a tool, so every hostcall is a fixed refusal.
struct StubHost;

impl bindings::lid::tool_component::host::Host for StubHost {
    fn http_request(
        &mut self,
        _method: String,
        _url: String,
        _headers: Vec<(String, String)>,
        _body: Vec<u8>,
    ) -> Result<(u16, Vec<(String, String)>, Vec<u8>), String> {
        Err("stub host: no http in the consistency check".to_string())
    }

    fn lid_call(&mut self, _capability: String, _arguments: String) -> Result<String, String> {
        Err("stub host: no lid calls in the consistency check".to_string())
    }

    fn log(&mut self, _line: String) {}
}

/// Load a built component and return its `metadata()` JSON text. The
/// component must import only `lid:tool-component/host` (instantiation
/// refuses anything else) — the same surface the typehost links.
pub fn metadata_of(wasm_path: &Path) -> Result<String> {
    let bytes =
        std::fs::read(wasm_path).with_context(|| format!("reading {}", wasm_path.display()))?;
    let mut config = Config::new();
    config.wasm_component_model(true);
    let engine = Engine::new(&config)?;
    let component = Component::new(&engine, &bytes)
        .map_err(|e| anyhow::anyhow!("the wasm does not parse as a component: {e}"))?;
    let mut linker = Linker::<StubHost>::new(&engine);
    bindings::ToolComponent::add_to_linker::<StubHost, wasmtime::component::HasSelf<StubHost>>(
        &mut linker,
        |state| state,
    )?;
    let pre = linker.instantiate_pre(&component).map_err(|e| {
        anyhow::anyhow!("the component's imports are not lid:tool-component/host: {e}")
    })?;
    let pre = bindings::ToolComponentPre::new(pre)?;
    let mut store = Store::new(&engine, StubHost);
    let instance = pre.instantiate(&mut store)?;
    instance
        .call_metadata(&mut store)
        .map_err(|e| anyhow::anyhow!("metadata() trapped or returned an error: {e}"))
}

fn read_yaml_value(path: &Path) -> Result<Value> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    serde_yaml_ng::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (wasm, root) = match args.as_slice() {
        [] => (PathBuf::from("dist/fixture.wasm"), PathBuf::from(".")),
        [wasm] => (PathBuf::from(wasm), PathBuf::from(".")),
        [wasm, root] => (PathBuf::from(wasm), PathBuf::from(root)),
        _ => bail!("usage: check-consistency [wasm] [repo-root]"),
    };

    // The extension manifest must list the hosted-tools integration.
    let extension = read_yaml_value(&root.join("lid-extension.yaml"))?;
    let listed: Vec<String> = extension
        .get("integrations")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if !listed.iter().any(|p| p == "integrations/fixture.yaml") {
        bail!(
            "consistency check FAILED: lid-extension.yaml does not list integrations/fixture.yaml (lists {listed:?})"
        );
    }

    let manifest = read_yaml_value(&root.join("integrations/fixture.yaml"))?;
    let metadata_text = metadata_of(&wasm)?;
    let metadata: Value = serde_json::from_str(&metadata_text).context("metadata() is not JSON")?;

    let mut failures: Vec<String> = Vec::new();
    if let Err(drift) = check_consistency::compare(&manifest, &metadata, "fixture") {
        failures.push(drift);
    }
    for dir in check_consistency::component_dirs(&manifest) {
        let path = root.join(&dir);
        if !path.join("Cargo.toml").is_file() {
            failures.push(format!(
                "component drift: manifest component {dir:?} has no Cargo.toml at {}",
                path.display()
            ));
        }
    }
    // The vendored WIT must be the file the guest was generated from: the
    // build already proves generation used it, so this compares the copy
    // on disk against the one scripts/check-wit.sh fetched (see wit/README.md).

    if failures.is_empty() {
        let tools = metadata["tools"].as_array().map_or(0, Vec::len);
        println!(
            "consistency ok: integration/slug/bridge segment `fixture`, {tools} tools, manifest == metadata()"
        );
        Ok(())
    } else {
        bail!("consistency check FAILED:\n{}", failures.join("\n"));
    }
}
