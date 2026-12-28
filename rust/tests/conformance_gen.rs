#![forbid(unsafe_code)]

#[allow(dead_code)]
#[path = "conformance/anchors.rs"]
mod anchors;
#[allow(dead_code)]
#[path = "conformance/roster.rs"]
mod roster;
#[allow(dead_code)]
#[path = "conformance/s2_s3.rs"]
mod s2_s3;
#[allow(dead_code)]
#[path = "conformance/v2_cases.rs"]
mod v2_cases;
#[allow(dead_code)]
#[path = "conformance/wire_client.rs"]
mod wire_client;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn runtime_dir() -> Result<PathBuf, String> {
    let val = env::var("ORPHEUS_RUNTIME_DIR")
        .map_err(|_| "ORPHEUS_RUNTIME_DIR is required for conformance_gen".to_owned())?;
    let p = PathBuf::from(val);
    if !p.is_dir() {
        return Err(format!(
            "ORPHEUS_RUNTIME_DIR does not exist: {}",
            p.display()
        ));
    }
    Ok(p)
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        return Err("usage: conformance_gen <anchors|v2-catalog|o5-table>".to_owned());
    };
    match cmd {
        "anchors" => {
            let runtime = runtime_dir()?;
            let catalog = anchors::mine_practice_range_anchors(&runtime)?;
            anchors::validate_anchor_catalog(&catalog)?;
            let out = anchors::default_anchors_path();
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("create {}: {e}", parent.display()))?;
            }
            let json = serde_json::to_string_pretty(&catalog)
                .map_err(|e| format!("serialize anchors: {e}"))?;
            std::fs::write(&out, json).map_err(|e| format!("write {}: {e}", out.display()))?;
            println!("wrote {}", out.display());
            Ok(())
        }
        "v2-catalog" => {
            v2_cases::write_generated_v2_catalog()?;
            println!("wrote docs/CONFORMANCE_V2_CATALOG.md");
            Ok(())
        }
        "o5-table" => {
            let runtime = runtime_dir()?;
            let table = s2_s3::extract_o5_static_table(&runtime)?;
            let out = s2_s3::default_o5_static_table_path();
            s2_s3::save_o5_static_table(&table, &out)?;
            println!("wrote {}", out.display());
            Ok(())
        }
        other => Err(format!(
            "unknown generator '{other}'; expected anchors|v2-catalog|o5-table"
        )),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            orpheus_core::log_warn!("conformance_gen", "{msg}");
            ExitCode::from(1)
        }
    }
}
