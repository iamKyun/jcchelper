//! The application owns models/builtin. No catalog, download or mutable "active" pointer.
//! Never enumerate the user's model directories or use an earlier automatic installation.
use super::{augment_icons, current_roster, identity, roster, Pack, Roster, RUNTIME};
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{fs, path::Path};

// Pin the exact installed manifest to this EXE. A portable merge interrupted between
// versions cannot silently mix a new classifier with the previous season's labels.
const MANIFEST: &[u8] = include_bytes!("../../../models/builtin/manifest.json");

fn open(models: &Path) -> Result<Pack> {
    let dir = models.join("builtin");
    let file = dir.join("manifest.json");
    ensure!(fs::metadata(&file)?.len() == MANIFEST.len() as u64);
    ensure!(fs::read(file)? == MANIFEST);
    let manifest: Value = serde_json::from_slice(MANIFEST)?;
    ensure!(manifest["onnxruntime.dll"] == RUNTIME);
    Ok(Pack { dir, manifest })
}

// A season mismatch invalidates the bundle. Within the same season, each
// classifier still has to match its own full list, including the identity
// classifier's copy of the roster if names.json is damaged.
fn season_matches(db: &Value) -> bool {
    let bytes = include_bytes!("../../../models/builtin/names.json");
    serde_json::from_slice::<Roster>(bytes).is_ok_and(|r| db["set"].as_u64() == Some(r.set))
}

pub(super) fn candidate(models: &Path, db: &Value) -> Option<Pack> {
    if !season_matches(db) {
        return None;
    }
    open(models).ok().filter(|p| super::runtime(&p.dir))
}

// Report the installed bundle, independent of any manual fallback. No ONNX
// sessions are created. Run off the capture thread on season catalog changes.
pub(crate) fn status(models: &Path, db: &Value) -> Value {
    let set = &db["set"];
    let Ok(pack) = open(models).and_then(|p| p.bytes("onnxruntime.dll").map(|_| p)) else {
        return json!({"set":set,"phase":"error","detail":"内置清单或运行库损坏，请用完整安装包或便携包修复"});
    };
    if !season_matches(db) {
        return json!({"set":set,"phase":"incompatible","detail":"内置模型与当前赛季不匹配，使用基础识别"});
    }
    let mut ready = Vec::new();
    let mut damaged = Vec::new();
    let mut mismatch = Vec::new();
    let mut check = |key: &'static str, title: &'static str, files: &[&str], matched: bool| {
        // Classifiers already checked their files. Only reopen on failure
        // to distinguish a broken installation from a catalog change.
        if matched {
            ready.push(key);
        } else if files.is_empty() || files.iter().any(|file| pack.bytes(file).is_err()) {
            damaged.push(title);
        } else {
            mismatch.push(title);
        }
    };
    let names = roster(&pack, db).is_ok() && pack.bytes("names.onnx").is_ok();
    let identity = current_roster(db)
        .and_then(|r| identity::Classifier::bundled(&pack.dir, &pack.manifest, &r));
    let augments = augment_icons::Classifier::bundled(&pack.dir, &pack.manifest, db);
    check("board", "棋子定位", &[], pack.bytes("board.onnx").is_ok());
    check("names", "商店卡名", &["names.json", "names.onnx"], names);
    check("ocr", "中文补读", &[], pack.bytes("rec.onnx").is_ok());
    check(
        "augments",
        "强化图标",
        &["augments.json", "augments.onnx"],
        augments.is_some(),
    );
    check(
        "identity",
        "弈子身份",
        &["identity.json", "identity.onnx"],
        identity.is_some(),
    );
    let mut notices = Vec::new();
    if !mismatch.is_empty() {
        notices.push(format!("{}名单有变化，暂未启用", mismatch.join("、")));
    }
    if !damaged.is_empty() {
        notices.push(format!(
            "{}文件缺失或损坏，请用完整安装包或便携包修复",
            damaged.join("、")
        ));
    }
    let phase = if notices.is_empty() {
        notices.push(String::from("已内置 · 随应用更新"));
        "ready"
    } else if ready.is_empty() {
        "error"
    } else {
        "partial"
    };
    let mut report = json!({"set":set,"phase":phase,"detail":notices.join("。"),"features":ready});
    if let Some(net) = identity {
        let coverage = net.coverage();
        report["identityIds"] = json!(coverage.active);
        report["withdrawnIds"] = json!(coverage.withdrawn);
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::vision;
    use anyhow::Context;
    use std::{collections::HashSet, io::Read, path::PathBuf};

    fn project() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .to_owned()
    }

    fn database(models: &Path) -> Result<Value> {
        let pack = open(models)?;
        let roster: Roster = serde_json::from_slice(&pack.bytes("names.json")?)?;
        let augments: Value = serde_json::from_slice(&pack.bytes("augments.json")?)?;
        let mut deck = json!({});
        for pair in augments["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g.as_array().unwrap())
        {
            deck[pair[0].as_str().unwrap()] = pair[1].clone();
        }
        Ok(json!({"set":roster.set,"heroes":roster.labels.iter()
            .map(|(id,name)| json!({"id":id,"name":name})).collect::<Vec<_>>(),"hex":deck}))
    }

    #[test]
    fn built_in_models_run_without_a_network_or_existing_cache() -> Result<()> {
        let models = project().join("models");
        let db = database(&models)?;
        let report = status(&models, &db);
        assert_eq!(report["phase"], "ready");
        let active = report["identityIds"].as_array().unwrap();
        let withdrawn = report["withdrawnIds"].as_array().unwrap();
        let identity: Value = serde_json::from_slice(&open(&models)?.bytes("identity.json")?)?;
        assert_eq!(
            identity["ids"].as_array().unwrap().len(),
            active.len() + withdrawn.len()
        );
        assert!(withdrawn.iter().all(|id| !active.contains(id)));
        assert!(active.len() >= 2);
        if identity["sha256"] == "7ca5198c246767b1d9e19f8d5f5fbfa33c60ea29a7b58b31f964d2fe93ba2841"
        {
            assert_eq!(active.len(), 21);
            assert_eq!(withdrawn, &[json!("1550")]);
        } else if identity["sha256"]
            == "fe59b2b762c657d080d0b6692625855dd2626372c6682e150a21bb6f4ab40506"
        {
            assert_eq!(active.len(), 60);
            assert!(withdrawn.is_empty());
            assert!(active.contains(&json!("1550")));
        }
        let pack = candidate(&models, &db).context("缺少内置模型")?;
        vision::check_models(&pack.dir, &db)?;
        Ok(())
    }

    #[test]
    fn automatic_cache_is_ignored_and_wrong_seasons_are_rejected() -> Result<()> {
        let models = project().join("models");
        let db = database(&models)?;
        let temp = tempfile::tempdir()?;
        let legacy = temp.path().join("vision-auto");
        fs::create_dir(&legacy)?;
        fs::write(legacy.join("active.json"), b"legacy")?;
        assert!(candidate(temp.path(), &db).is_none());
        assert_eq!(status(temp.path(), &db)["phase"], "error");
        assert_eq!(fs::read(legacy.join("active.json"))?, b"legacy");
        let builtin = temp.path().join("builtin");
        fs::create_dir(&builtin)?;
        fs::write(builtin.join("manifest.json"), vec![b' '; MANIFEST.len()])?;
        assert!(open(temp.path()).is_err());
        fs::write(builtin.join("manifest.json"), MANIFEST)?;
        assert!(candidate(temp.path(), &db).is_none());
        for key in ["set", "heroes", "hex"] {
            let mut changed = db.clone();
            match key {
                "heroes" => changed["heroes"][0]["name"] = json!("另一种形态"),
                "set" => changed["set"] = json!(999),
                _ => changed["hex"]["0"] = json!("其他强化"),
            };
            let report = status(&models, &changed);
            let local = vision::Local::open(&project().join("data/img"), &changed);
            match key {
                "set" => {
                    assert_eq!(report["phase"], "incompatible");
                    assert!(report.get("identityIds").is_none());
                    assert!(candidate(&models, &changed).is_none());
                }
                "heroes" => {
                    assert_eq!(report["phase"], "partial");
                    assert_eq!(report["features"], json!(["board", "ocr", "augments"]));
                    assert!(report.get("identityIds").is_none());
                    assert!(
                        local.identity.is_none()
                            && local.roster.is_none()
                            && local.augments.is_some()
                    );
                }
                _ => {
                    assert_eq!(report["phase"], "partial");
                    assert_eq!(
                        report["features"],
                        json!(["board", "names", "ocr", "identity"])
                    );
                    assert!(report["identityIds"].is_array());
                    assert!(
                        local.identity.is_some()
                            && local.roster.is_some()
                            && local.augments.is_none()
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn damaged_files_are_isolated_and_only_matching_manual_pairs_can_fill_gaps() -> Result<()> {
        let original = project().join("models");
        let db = database(&original)?;
        // Avoid pinning a temporary DLL for the lifetime of the test process.
        ensure!(vision::runtime(&original.join("builtin")));
        let home = tempfile::tempdir()?;
        let icons = home.path().join("data/img");
        let models = home.path().join("models");
        let builtin = models.join("builtin");
        let manual = models.join("vision");
        fs::create_dir_all(&builtin)?;
        let copy = |dst: &Path, files: &[&str]| -> Result<()> {
            fs::create_dir_all(dst)?;
            for file in files {
                fs::copy(original.join("builtin").join(file), dst.join(file))?;
            }
            Ok(())
        };
        copy(
            &builtin,
            &[
                "manifest.json",
                "onnxruntime.dll",
                "board.onnx",
                "rec.onnx",
                "names.onnx",
                "identity.json",
                "identity.onnx",
                "augments.json",
                "augments.onnx",
            ],
        )?;
        let report = status(&models, &db);
        assert_eq!(report["phase"], "partial");
        assert_eq!(
            report["features"],
            json!(["board", "ocr", "augments", "identity"])
        );
        let local = vision::Local::open(&icons, &db);
        assert!(local.roster.is_none() && local.name_pack.is_none());
        assert!(local.identity.is_some() && local.augments.is_some());
        copy(&manual, &["manifest.json", "names.json", "names.onnx"])?;
        let local = vision::Local::open(&icons, &db);
        assert_eq!(local.name_pack.unwrap().dir, manual);
        assert_eq!(local.pack.unwrap().dir, builtin);
        copy(&builtin, &["names.json"])?;
        let local = vision::Local::open(&icons, &db);
        assert_eq!(local.name_pack.unwrap().dir, builtin);
        // Same-length damage has to fail before selecting the classifier.
        for file in ["identity.onnx", "augments.onnx", "board.onnx"] {
            let path = builtin.join(file);
            let mut data = fs::read(&path)?;
            data[0] ^= 1;
            fs::write(path, data)?;
        }
        let report = status(&models, &db);
        assert_eq!(report["phase"], "partial");
        assert_eq!(report["features"], json!(["names", "ocr"]));
        assert!(report.get("identityIds").is_none());
        let local = vision::Local::open(&icons, &db);
        assert!(local.identity.is_none() && local.augments.is_none());
        copy(&models.join("identity"), &["identity.onnx"])?;
        copy(&models.join("augments"), &["augments.json"])?;
        let local = vision::Local::open(&icons, &db);
        assert!(local.identity.is_none() && local.augments.is_none());
        copy(&models.join("identity"), &["identity.json"])?;
        copy(&models.join("augments"), &["augments.onnx"])?;
        let mut local = vision::Local::open(&icons, &db);
        local.identity.as_mut().unwrap().verify()?;
        local.augments.as_mut().unwrap().verify()?;
        // The settings row describes the bundle, not tests or manual directories.
        assert_eq!(status(&models, &db), report);
        fs::write(builtin.join("onnxruntime.dll"), b"invalid")?;
        assert_eq!(status(&models, &db)["phase"], "error");
        assert!(vision::Local::open(&icons, &db).pack.is_none());
        Ok(())
    }

    #[test]
    fn source_archive_includes_editable_weights_and_training_code() -> Result<()> {
        let models = project().join("models");
        let pack = open(&models)?;
        let bytes = pack.bytes("source.zip")?;
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
        let mut found = HashSet::new();
        let mut total = 0;
        for index in 0..zip.len() {
            let mut file = zip.by_index(index)?;
            let name = file.name()?.into_owned();
            assert!(file.enclosed_name().is_some() && file.is_file() && !file.is_symlink());
            assert!(name.starts_with("source/") && found.insert(name));
            let len = file.size();
            total += len;
            assert!(len > 0 && total <= 80 * 1024 * 1024);
            assert_eq!(
                std::io::copy(&mut (&mut file).take(len + 1), &mut std::io::sink())?,
                len
            );
        }
        for key in ["board", "augments", "identity"] {
            assert!(found.contains(&format!("source/{key}.safetensors")));
            assert!(found.contains(&format!("source/tools/vision/train_{key}.py")));
        }
        assert!(found.contains("source/names.safetensors"));
        for script in [
            "restore_board.py",
            "train_shop_names.py",
            "shop_weights.py",
            "identity_supplement.py",
        ] {
            assert!(found.contains(&format!("source/tools/vision/{script}")));
        }
        assert!(found
            .iter()
            .any(|name| name.starts_with("source/ultralytics-") && name.ends_with(".tar.gz")));
        Ok(())
    }

    #[test]
    #[ignore = "requires local DataTFT and PC replay fixtures"]
    fn installed_models_recognize_local_pc_frames() -> Result<()> {
        let work = std::env::var_os("BUDDY_VISION_TEST_WORK")
            .map(PathBuf::from)
            .unwrap_or_else(|| project().join(".work"));
        let home = std::env::var_os("BUDDY_VISION_TEST_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(project);
        let library = std::env::var_os("BUDDY_VISION_TEST_LIBRARY")
            .map(PathBuf::from)
            .unwrap_or_else(|| work.join("datatft-test"));
        let db = crate::data::load(&library).context("DataTFT 资料")?;
        let models = home.join("models");
        let report = status(&models, &db);
        assert_eq!(report["phase"], "ready");
        let local = vision::Local::open(&home.join("data/img"), &db);
        assert_eq!(
            local.pack.context("未加载内置模型")?.dir,
            models.join("builtin")
        );
        vision::check_models(&models.join("builtin"), &db)?;
        vision::check_installed_classifiers(&home.join("data/img"), &db, &work)?;
        println!(
            "五个内置模型通过 CPU 推理及实图检查，弈子身份启用 {} 类",
            report["identityIds"].as_array().unwrap().len()
        );
        Ok(())
    }
}
