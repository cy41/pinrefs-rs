use crate::model::{Item, MAX_IMAGE};
use anyhow::{Result, ensure};
use image::{ImageFormat, ImageReader, Limits};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::{fs, path::Path, thread};

#[derive(Clone)]
pub struct Record {
    pub digest: String,
    pub size: u64,
    pub file: String,
}

impl Record {
    pub fn apply(&self, item: &mut Item) {
        item.sha256.clone_from(&self.digest);
        item.file.clone_from(&self.file);
        item.bytes = Some(self.size);
        item.recorded = true;
    }
}

pub fn inspect(data: &[u8], item: &Item) -> Result<Record> {
    let size = data.len() as u64;
    ensure!(
        (1..=MAX_IMAGE).contains(&size),
        "The image is empty or exceeds 32 MiB"
    );
    let format = image::guess_format(data)?;
    // 部分解码器读完像素就返回，不能据此认定传输完整。
    let (suffix, complete) = match format {
        ImageFormat::Jpeg => {
            // 旧图集中允许终止标记后的零填充，摘要仍包含全部字节。
            let end = data.iter().rposition(|&b| b != 0).map_or(0, |i| i + 1);
            ("jpg", data[..end].ends_with(b"\xff\xd9"))
        }
        ImageFormat::Png => ("png", data.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")),
        ImageFormat::WebP => (
            "webp",
            data.get(4..8) == Some(&(size as u32 - 8).to_le_bytes()[..]),
        ),
        ImageFormat::Gif => ("gif", data.ends_with(b";")),
        _ => anyhow::bail!("Unsupported image format"),
    };
    ensure!(
        complete,
        "The image is missing its end marker or its length is incorrect"
    );
    let reader = || ImageReader::with_format(Cursor::new(data), format);
    let dims = reader().into_dimensions()?;
    ensure!(
        dims == (item.width, item.height),
        "Expected {} × {} pixels but found {} × {}",
        item.width,
        item.height,
        dims.0,
        dims.1
    );
    let mut decoder = reader();
    let mut limits = Limits::default();
    limits.max_alloc = Some(512 * 1024 * 1024);
    limits.max_image_width = Some(item.width);
    limits.max_image_height = Some(item.height);
    decoder.limits(limits);
    decoder.decode()?;
    let digest = format!("{:x}", Sha256::digest(data));
    Ok(Record {
        file: format!("images/{digest}.{suffix}"),
        size,
        digest,
    })
}

pub fn verified(root: &Path, item: &Item) -> Option<Record> {
    if !item.valid_record() || root.join("images").is_symlink() {
        return None;
    }
    let path = root.join(&item.file);
    let meta = fs::symlink_metadata(&path).ok()?;
    if !meta.file_type().is_file() || Some(meta.len()) != item.bytes {
        return None;
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_IMAGE + 1)
        .read_to_end(&mut data)
        .ok()?;
    let record = inspect(&data, item).ok()?;
    (record.digest == item.sha256 && record.file == item.file && Some(record.size) == item.bytes)
        .then_some(record)
}

pub fn verify_all(root: &Path, items: &[Item]) -> Vec<Option<Record>> {
    verify_batch(items, |item| verified(root, item))
}

fn verify_batch(
    items: &[Item],
    verify: impl Fn(&Item) -> Option<Record> + Sync,
) -> Vec<Option<Record>> {
    let mut seen = HashMap::new();
    let mut jobs = Vec::new();
    let positions: Vec<_> = items
        .iter()
        .map(|item| {
            let size = item.bytes?;
            let key = (&item.file, size, &item.sha256, item.width, item.height);
            Some(*seen.entry(key).or_insert_with(|| {
                let position = jobs.len();
                jobs.push(item);
                position
            }))
        })
        .collect();
    if jobs.is_empty() {
        return vec![None; items.len()];
    }

    // 先做占用最大的任务，剩余任务可以用更多核。回填位置不随调度顺序变化。
    let mut records = vec![None; jobs.len()];
    let mut queue: Vec<_> = jobs.into_iter().zip(&mut records).collect();
    queue.sort_by_key(|(item, _)| memory_workers(item));
    let cpus = thread::available_parallelism().map_or(1, usize::from);
    let mut queue = queue.into_iter();
    while let Some((item, slot)) = queue.next() {
        let workers = cpus.min(memory_workers(item));
        let verify = &verify;
        thread::scope(|scope| {
            for (other, out) in queue.by_ref().take(workers - 1) {
                scope.spawn(move || *out = verify(other));
            }
            *slot = verify(item);
        });
    }
    positions
        .into_iter()
        .map(|position| position.and_then(|index| records[index].clone()))
        .collect()
}

fn memory_workers(item: &Item) -> usize {
    const PARALLEL_MEMORY: u64 = 256 * 1024 * 1024;
    let pixels = u64::from(item.width) * u64::from(item.height);
    if pixels > 12_000_000 {
        return 1;
    }
    // 按两份 16 位 RGBA 像素缓冲和压缩数据估算每个任务的峰值。
    let estimate = pixels * 16 + item.bytes.unwrap_or_default().min(MAX_IMAGE);
    (PARALLEL_MEMORY / estimate.max(1)).clamp(1, 4) as usize
}

#[cfg(test)]
pub fn sample(format: ImageFormat) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(3, 2, image::Rgb([18, 55, 78]))
        .write_to(&mut buf, format)
        .unwrap();
    buf.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_payload_is_rejected_even_when_pixels_decode() {
        let item = Item {
            width: 3,
            height: 2,
            ..Item::default()
        };
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::WebP,
            ImageFormat::Gif,
        ] {
            let mut data = sample(format);
            data.pop();
            assert!(
                inspect(&data, &item).is_err(),
                "Reject {format:?} data with the last byte missing"
            );
        }
    }

    #[test]
    fn legacy_jpeg_allows_trailing_zero_padding() {
        let item = Item {
            width: 3,
            height: 2,
            ..Item::default()
        };
        let mut data = sample(ImageFormat::Jpeg);
        data.extend([0; 16]);
        assert!(inspect(&data, &item).is_ok());
        data.push(1);
        assert!(inspect(&data, &item).is_err());
    }
    #[test]
    fn supported_formats() {
        let item = Item {
            width: 3,
            height: 2,
            ..Item::default()
        };
        for (format, ext) in [
            (ImageFormat::Jpeg, "jpg"),
            (ImageFormat::Png, "png"),
            (ImageFormat::WebP, "webp"),
            (ImageFormat::Gif, "gif"),
        ] {
            let data = sample(format);
            let record = inspect(&data, &item).unwrap();
            assert!(record.file.ends_with(ext));
            assert!(inspect(&data[..data.len() / 3], &item).is_err());
            assert!(
                inspect(
                    &data,
                    &Item {
                        width: 2,
                        ..item.clone()
                    }
                )
                .is_err()
            );
        }
        assert!(inspect(b"<html>access denied</html>", &item).is_err());
    }

    #[test]
    fn batch_checks_each_distinct_record_once_and_preserves_order() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("images")).unwrap();
        let mut item = Item {
            width: 3,
            height: 2,
            ..Item::default()
        };
        let data = sample(ImageFormat::Png);
        let record = inspect(&data, &item).unwrap();
        record.apply(&mut item);
        fs::write(root.path().join(&record.file), data).unwrap();

        let wrong_size = Item {
            bytes: item.bytes.map(|bytes| bytes + 1),
            ..item.clone()
        };
        let wrong_width = Item {
            width: 7_000_000,
            ..item.clone()
        };
        let missing = Item {
            bytes: None,
            ..item.clone()
        };
        let items = [
            wrong_width.clone(),
            item.clone(),
            missing,
            wrong_size,
            wrong_width,
            item,
        ];
        let calls = AtomicUsize::new(0);
        let results = verify_batch(&items, |item| {
            calls.fetch_add(1, Ordering::Relaxed);
            verified(root.path(), item)
        });
        assert_eq!(calls.load(Ordering::Relaxed), 3);
        assert_eq!(
            results.iter().map(Option::is_some).collect::<Vec<_>>(),
            [false, true, false, false, false, true]
        );
        assert_eq!(
            verify_all(root.path(), &items)[5].as_ref().unwrap().digest,
            record.digest
        );
    }

    #[test]
    fn batch_limits_memory_and_worker_count() {
        let small = Item {
            width: 1_000,
            height: 1_000,
            bytes: Some(1_000_000),
            ..Item::default()
        };
        let medium = Item {
            width: 2_000,
            height: 2_500,
            ..small.clone()
        };
        let large = Item {
            width: 4_000,
            height: 3_001,
            ..small.clone()
        };
        assert_eq!(memory_workers(&small), 4);
        assert_eq!(memory_workers(&medium), 3);
        assert_eq!(memory_workers(&large), 1);
    }
}
