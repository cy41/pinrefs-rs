//! 每个目录对应一个不可混写的选择。下载成功一条就更新可恢复的清单。
use crate::{
    gallery, media,
    model::{Item, Plan, SCHEMA},
    network::NetworkError,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use tempfile::Builder;

const MANIFEST: &str = "manifest.json";
const INDEX: &str = "index.html";
const LOCK: &str = ".pinrefs.lock";
const STAGING_PREFIX: &str = ".pinrefs-tmp-";
const MAX_JSON: u64 = 4 * 1024 * 1024;

pub fn read_input(path: &Path, stored: bool) -> Result<Plan> {
    let mut data = Vec::new();
    if !stored && path == Path::new("-") {
        std::io::stdin().take(MAX_JSON + 1).read_to_end(&mut data)?;
    } else {
        ensure!(
            path.is_file() && !path.is_symlink(),
            "The JSON file does not exist or is a symbolic link"
        );
        File::open(path)?
            .take(MAX_JSON + 1)
            .read_to_end(&mut data)?;
    }
    ensure!(data.len() as u64 <= MAX_JSON, "The JSON file exceeds 4 MiB");
    let raw = serde_json::from_slice(&data).context("The input is not valid JSON")?;
    Plan::parse(&raw, stored)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut temp = Builder::new()
        .prefix(STAGING_PREFIX)
        .rand_bytes(6)
        .tempfile_in(path.parent().context("Invalid output path")?)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

fn checkpoint(root: &Path, plan: &Plan) -> Result<()> {
    let mut value = serde_json::to_value(plan)?;
    value["schema"] = json!(SCHEMA);
    let mut data = serde_json::to_vec_pretty(&value)?;
    data.push(b'\n');
    write_file(&root.join(MANIFEST), &data)
}

fn read(root: &Path) -> Result<Plan> {
    ensure!(
        root.is_dir() && !root.is_symlink(),
        "The gallery directory does not exist or is a symbolic link"
    );
    read_input(&root.join(MANIFEST), true)
}

fn status(root: &Path, plan: &Plan, invalid: &[usize]) -> Value {
    let mut pending = Vec::new();
    let mut unique = HashSet::new();
    for (n, item) in plan.items.iter().enumerate() {
        if !item.recorded {
            pending.push(n + 1);
        } else if !invalid.contains(&(n + 1)) {
            unique.insert(&item.sha256);
        }
    }
    let index = root.join(INDEX);
    json!({
        "title":plan.title,"path":root,"planned":plan.items.len(),
        "count":plan.items.len()-invalid.len()-pending.len(),"unique_count":unique.len(),
        "invalid":invalid,"pending":pending,"gallery":(index.is_file()&&!index.is_symlink()).then_some(index),
        "manifest":root.join(MANIFEST),"items":plan.items,
    })
}

pub fn list(root: &Path, verify: bool) -> Result<Value> {
    let plan = read(root)?;
    let records = verify.then(|| media::verify_all(root, &plan.items));
    let invalid: Vec<usize> = plan
        .items
        .iter()
        .enumerate()
        .filter(|(n, i)| {
            i.recorded
                && records
                    .as_ref()
                    .map_or_else(|| !i.valid_record(), |r| r[*n].is_none())
        })
        .map(|(n, _)| n + 1)
        .collect();
    let mut out = status(root, &plan, &invalid);
    out["verified"] = json!(verify);
    Ok(out)
}

fn prepare(root: &Path, new: Option<Plan>) -> Result<Plan> {
    if root.join(MANIFEST).exists() || new.is_none() {
        let existing = read(root)?;
        if let Some(new) = new {
            let clean = Plan::parse(&serde_json::to_value(&existing)?, false)?;
            ensure!(
                new == clean,
                "This directory already contains a different selection. Choose a different output directory or run pinrefs resume for the existing gallery"
            );
        }
        return Ok(existing);
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        // 强退可能在首次清单提交前遗留本工具的暂存文件。只跳过，绝不删除。
        let staged = name
            .to_str()
            .and_then(|s| s.strip_prefix(STAGING_PREFIX))
            .is_some_and(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
            && entry.file_type()?.is_file();
        ensure!(
            name == LOCK || name == ".DS_Store" || staged,
            "Choose an empty output directory"
        );
    }
    let plan = new.context("Missing gallery manifest")?;
    checkpoint(root, &plan)?;
    Ok(plan)
}

type ImageKey = (String, u32, u32);
fn key(item: &Item) -> ImageKey {
    (item.src.clone(), item.width, item.height)
}

pub fn archive(
    root: &Path,
    new: Option<Plan>,
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Value> {
    if new.is_some() {
        fs::create_dir_all(root)?;
    }
    ensure!(
        root.is_dir()
            && !root.is_symlink()
            && [MANIFEST, INDEX, LOCK, "images"]
                .iter()
                .all(|p| !root.join(p).is_symlink()),
        "The gallery directory does not exist or contains a symbolic link"
    );
    let lock = File::options()
        .create(true)
        .read(true)
        .append(true)
        .open(root.join(LOCK))?;
    lock.try_lock()
        .context("Another process is updating this gallery")?;
    let mut plan = prepare(root, new)?;
    fs::create_dir_all(root.join("images"))?;
    let mut known = HashMap::new();
    let mut good = HashSet::new();
    // 先核对所有本地文件。同一地址即使后面才出现有效副本也可以免下载。
    for (n, record) in media::verify_all(root, &plan.items).into_iter().enumerate() {
        if let Some(record) = record {
            known.insert(key(&plan.items[n]), record);
            good.insert(n);
        }
    }
    let mut transferred = 0;
    let mut blocked = false;
    let mut failed = Vec::new();
    let mut changed = Vec::new();
    for n in 0..plan.items.len() {
        let item = &plan.items[n];
        if good.contains(&n) {
            continue;
        }
        let identity = key(item);
        let result = if let Some(record) = known.get(&identity) {
            Ok((record.clone(), None))
        } else if blocked {
            continue;
        } else {
            fetch(&item.src).and_then(|data| Ok((media::inspect(&data, item)?, Some(data))))
        };
        match result {
            Ok((record, data)) => {
                let item = &mut plan.items[n];
                // 上游可能替换或重新编码原图。保留原路径，明确报告内容变化。
                if item.valid_record() && item.sha256 != record.digest {
                    changed.push(
                        json!({"index":n+1,"previous_sha256":item.sha256,"sha256":record.digest}),
                    );
                }
                record.apply(item);
                if let Some(data) = data {
                    if media::verified(root, item).is_none() {
                        write_file(&root.join(&record.file), &data)?;
                    }
                    transferred += 1;
                }
                known.insert(identity, record);
                good.insert(n);
                checkpoint(root, &plan)?;
            }
            Err(err) => {
                blocked |= err
                    .downcast_ref::<NetworkError>()
                    .is_some_and(|e| matches!(e.status, Some(401 | 403 | 429)));
                failed.push(json!({"index":n+1,"error":err.to_string()}));
            }
        }
    }
    let mut seen = HashSet::new();
    let items: Vec<_> = plan
        .items
        .iter()
        .enumerate()
        .filter(|(n, i)| good.contains(n) && seen.insert(&i.sha256))
        .map(|(_, i)| i)
        .collect();
    write_file(
        &root.join(INDEX),
        gallery::render(&plan.title, &items)?.as_bytes(),
    )?;
    let invalid: Vec<usize> = plan
        .items
        .iter()
        .enumerate()
        .filter(|(n, i)| i.recorded && !good.contains(n))
        .map(|(n, _)| n + 1)
        .collect();
    let mut out = status(root, &plan, &invalid);
    out["failed"] = json!(failed);
    if !changed.is_empty() {
        out["changed"] = json!(changed);
    }
    out["cached"] = json!(good.len() - transferred);
    out["downloaded"] = json!(transferred);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageFormat;
    fn data() -> Vec<u8> {
        media::sample(ImageFormat::Png)
    }
    fn plan() -> Plan {
        Plan {
            title: "练习".into(),
            source_url: String::new(),
            items: (1..=3)
                .map(|id| {
                    Item::parse(&json!({
                        "id":id, "src":format!("https://i.pinimg.com/originals/{id}.png"),
                        "width":3, "height":2,
                    }))
                    .unwrap()
                })
                .collect(),
        }
    }
    #[test]
    fn save_retries_interrupted_first_checkpoint_without_touching_unrelated_files() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        fs::write(p.join(".pinrefs-tmp-Ab123c"), b"incomplete").unwrap();
        fs::write(p.join(".tmpOther"), b"unrelated").unwrap();
        assert!(archive(p, Some(plan()), |_| panic!()).is_err());
        assert_eq!(fs::read(p.join(".tmpOther")).unwrap(), b"unrelated");
        fs::remove_file(p.join(".tmpOther")).unwrap();
        assert_eq!(
            archive(p, Some(plan()), |_| Ok(data())).unwrap()["count"],
            3
        );
    }
    #[test]
    fn interrupted_then_reuse_dedup_and_repair() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let mut calls = 0;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            archive(root, Some(plan()), |_| {
                calls += 1;
                assert!(calls < 2, "Simulated process interruption");
                Ok(data())
            })
        }));
        assert!(result.is_err());
        assert_eq!(list(root, true).unwrap()["pending"], json!([2, 3]));
        let r = archive(root, None, |_| Ok(data())).unwrap();
        assert_eq!(
            (r["downloaded"].as_u64(), r["cached"].as_u64()),
            (Some(2), Some(1))
        );
        assert_eq!(r["unique_count"], 1);
        assert_eq!(fs::read_dir(root.join("images")).unwrap().count(), 1);
        let path = root.join(r["items"][0]["file"].as_str().unwrap());
        fs::write(&path, b"broken").unwrap();
        assert_eq!(list(root, true).unwrap()["invalid"], json!([1, 2, 3]));
        archive(root, None, |_| Ok(data())).unwrap();
        assert_eq!(fs::read(path).unwrap(), data());
        assert_eq!(archive(root, None, |_| panic!()).unwrap()["cached"], 3);
    }
    #[test]
    fn stops_on_denial_and_leaves_pending() {
        for status in [401, 403, 429] {
            let root = tempfile::tempdir().unwrap();
            let mut n = 0;
            let r = archive(root.path(), Some(plan()), |_| {
                n += 1;
                Err(NetworkError {
                    status: Some(status),
                    reason: "Test network error",
                }
                .into())
            })
            .unwrap();
            assert_eq!(n, 1);
            assert_eq!(r["pending"], json!([1, 2, 3]));
            assert_eq!(r["failed"][0]["index"], 1);
        }
    }
    #[test]
    fn mutual_exclusion() {
        let root = tempfile::tempdir().unwrap();
        let lock = File::create(root.path().join(LOCK)).unwrap();
        lock.try_lock().unwrap();
        assert!(archive(root.path(), Some(plan()), |_| panic!()).is_err());
    }
    #[test]
    fn changed_digest_gets_separate_filename_and_explicit_report() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        let r = archive(p, Some(plan()), |_| Ok(data())).unwrap();
        let path = p.join(r["items"][0]["file"].as_str().unwrap());
        fs::write(&path, b"broken").unwrap();
        let r2 = archive(p, None, |_| Ok(media::sample(ImageFormat::WebP))).unwrap();
        assert_eq!(r2["downloaded"], 3);
        assert_eq!(r2["invalid"], json!([]));
        assert_eq!(r2["changed"][0]["previous_sha256"], r["items"][0]["sha256"]);
        assert_ne!(r2["items"][0]["file"], r["items"][0]["file"]);
        assert_eq!(fs::read(path).unwrap(), b"broken");
        assert_eq!(list(p, true).unwrap()["count"], 3);
    }
}
