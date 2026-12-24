//! 离线检查自包含的 AVC MP4，不调用系统解码器。
use anyhow::{Context, Result, bail, ensure};
use std::{collections::BTreeMap, ops::Range};

pub fn validate(data: &[u8], width: u32, height: u32) -> Result<()> {
    let (actual_width, actual_height) = dimensions(data)?;
    ensure!(
        (actual_width, actual_height) == (width, height),
        "Expected {width} × {height} pixels but found {actual_width} × {actual_height}"
    );
    Ok(())
}

pub fn dimensions(data: &[u8]) -> Result<(u32, u32)> {
    let mut boxes = Boxes::new(data);
    let mut file_type = None;
    let mut movie = None;
    let mut media = Media {
        data,
        ranges: Vec::new(),
    };
    while let Some(atom) = boxes.next()? {
        match &atom.kind {
            b"ftyp" => set_once(&mut file_type, atom.body)?,
            b"moov" => set_once(&mut movie, atom.body)?,
            b"mdat" if !atom.body.is_empty() => {
                // 给索引占用设置上限，即使文件由大量极小的 mdat 组成。
                ensure!(media.ranges.len() < 16_384, "Too many MP4 media boxes");
                media.ranges.push(atom.end - atom.body.len()..atom.end);
            }
            b"sidx" => check_index(atom, data.len())?,
            _ => (),
        }
    }
    let file_type = file_type.context("Missing MP4 file type")?;
    ensure!(
        file_type.len() >= 8
            && file_type.len() % 4 == 0
            && (mp4_brand(&file_type[..4])
                || file_type[8..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|brand| mp4_brand(brand))),
        "Unsupported MP4 file type"
    );
    ensure!(!media.ranges.is_empty(), "Missing MP4 media data");
    let movie = movie.context("Missing MP4 movie box")?;
    check_clock(required(movie, b"mvhd")?, 100, 112)?;

    let mut tracks = BTreeMap::new();
    let mut video_id = None;
    let mut boxes = Boxes::new(movie);
    while let Some(atom) = boxes.next()? {
        if &atom.kind != b"trak" {
            continue;
        }
        let (id, track) = Track::read(atom.body)?;
        if track.avc.is_some() {
            set_once(&mut video_id, id).context("Expected a single MP4 video track")?;
        }
        ensure!(tracks.insert(id, track).is_none(), "Duplicate MP4 track ID");
    }
    let video_id = video_id.context("Missing MP4 video track")?;
    if let Some(extends) = find(movie, b"mvex")? {
        let mut boxes = Boxes::new(extends);
        while let Some(atom) = boxes.next()? {
            if &atom.kind != b"trex" {
                continue;
            }
            let mut fields = full(atom.body, 0, 0)?.2;
            ensure!(fields.len() == 20, "Invalid MP4 track defaults");
            let id = word(&mut fields)?;
            let track = tracks.get_mut(&id).context("Unknown MP4 track ID")?;
            let description = word(&mut fields)?;
            let _duration = word(&mut fields)?;
            let size = word(&mut fields)? as usize;
            set_once(&mut track.defaults, (description, size))?;
        }
    }
    for track in tracks.values_mut() {
        track.check_chunks(&media)?;
    }

    let mut boxes = Boxes::new(data);
    let mut last_sequence = None;
    while let Some(atom) = boxes.next()? {
        if &atom.kind == b"moof" {
            check_fragment(atom, &mut tracks, &media, &mut last_sequence)?;
        }
    }
    let video = &tracks[&video_id];
    ensure!(video.end != 0, "Missing MP4 video samples");
    Ok(video.avc.unwrap().dimensions)
}

fn mp4_brand(brand: &[u8]) -> bool {
    matches!(
        brand,
        b"isom" | b"mp41" | b"mp42" | b"avc1" | b"M4V " | b"cmfc" | b"cmfs" | b"cmfv"
    ) || (brand.starts_with(b"iso") && matches!(brand[3], b'2'..=b'9'))
}

struct Atom<'a> {
    kind: [u8; 4],
    body: &'a [u8],
    start: usize,
    end: usize,
}

struct Boxes<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Boxes<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn next(&mut self) -> Result<Option<Atom<'a>>> {
        let mut fields = &self.bytes[self.offset..];
        if fields.is_empty() {
            return Ok(None);
        }
        let short_size = word(&mut fields)?;
        let kind = take(&mut fields, 4)?.try_into().unwrap();
        let rest_len = self.bytes.len() - self.offset;
        let size = match short_size {
            0 => rest_len,
            1 => usize::try_from(wide(&mut fields)?)?,
            size => size as usize,
        };
        if &kind == b"uuid" {
            take(&mut fields, 16)?;
        }
        let header = rest_len - fields.len();
        ensure!(
            (header..=rest_len).contains(&size),
            "Invalid or truncated MP4 box"
        );
        let start = self.offset;
        self.offset += size;
        Ok(Some(Atom {
            kind,
            body: &fields[..size - header],
            start,
            end: self.offset,
        }))
    }
}

fn set_once<T>(slot: &mut Option<T>, value: T) -> Result<()> {
    ensure!(slot.is_none(), "Duplicate MP4 box");
    *slot = Some(value);
    Ok(())
}

fn find<'a>(data: &'a [u8], kind: &[u8; 4]) -> Result<Option<&'a [u8]>> {
    let mut boxes = Boxes::new(data);
    let mut result = None;
    while let Some(atom) = boxes.next()? {
        if &atom.kind == kind {
            set_once(&mut result, atom.body)?;
        }
    }
    Ok(result)
}

fn required<'a>(data: &'a [u8], kind: &[u8; 4]) -> Result<&'a [u8]> {
    find(data, kind)?.with_context(|| format!("Missing MP4 {} box", String::from_utf8_lossy(kind)))
}

fn take<'a>(data: &mut &'a [u8], size: usize) -> Result<&'a [u8]> {
    let (value, rest) = data
        .split_at_checked(size)
        .context("Truncated MP4 fields")?;
    *data = rest;
    Ok(value)
}

fn word(data: &mut &[u8]) -> Result<u32> {
    Ok(u32::from_be_bytes(take(data, 4)?.try_into().unwrap()))
}

fn wide(data: &mut &[u8]) -> Result<u64> {
    Ok(u64::from_be_bytes(take(data, 8)?.try_into().unwrap()))
}

fn short(data: &mut &[u8]) -> Result<u16> {
    Ok(u16::from_be_bytes(take(data, 2)?.try_into().unwrap()))
}

fn full(mut data: &[u8], max_version: u8, valid_flags: u32) -> Result<(u8, u32, &[u8])> {
    let bits = word(&mut data)?;
    let version = (bits >> 24) as u8;
    let flags = bits & 0x00ff_ffff;
    ensure!(
        version <= max_version && flags & !valid_flags == 0,
        "Unsupported MP4 box version or flags"
    );
    Ok((version, flags, data))
}

fn check_clock(data: &[u8], v0_len: usize, v1_len: usize) -> Result<()> {
    let (version, _, data) = full(data, 1, 0)?;
    let (len, offset) = if version == 0 {
        (v0_len, 8)
    } else {
        (v1_len, 16)
    };
    ensure!(
        data.len() >= len - 4 && word(&mut &data[offset..])? != 0,
        "Invalid MP4 time scale"
    );
    Ok(())
}

fn check_index(atom: Atom<'_>, file_len: usize) -> Result<()> {
    let (version, _, mut fields) = full(atom.body, 1, 0)?;
    let _id = word(&mut fields)?;
    ensure!(word(&mut fields)? != 0, "Invalid MP4 segment time scale");
    let offset = if version == 0 {
        take(&mut fields, 4)?;
        u64::from(word(&mut fields)?)
    } else {
        take(&mut fields, 8)?;
        wide(&mut fields)?
    };
    let count = (word(&mut fields)? & 0xffff) as usize;
    ensure!(fields.len() == count * 12, "Invalid MP4 segment index");
    let mut end = (atom.end as u64)
        .checked_add(offset)
        .context("Invalid MP4 segment offset")?;
    for row in fields.as_chunks::<12>().0 {
        let size = word(&mut &row[..4])? & 0x7fff_ffff;
        ensure!(size != 0, "Empty MP4 indexed segment");
        end = end
            .checked_add(u64::from(size))
            .context("Invalid MP4 segment size")?;
    }
    ensure!(end <= file_len as u64, "MP4 segment data is truncated");
    Ok(())
}

struct Media<'a> {
    data: &'a [u8],
    ranges: Vec<Range<usize>>,
}

impl<'a> Media<'a> {
    fn get(&self, start: usize, end: usize) -> Result<&'a [u8]> {
        let index = self.ranges.partition_point(|range| range.start <= start);
        ensure!(
            index != 0 && end <= self.ranges[index - 1].end,
            "MP4 sample data is outside mdat"
        );
        Ok(&self.data[start..end])
    }
}

#[derive(Clone, Copy)]
struct Avc {
    dimensions: (u32, u32),
    length_bytes: usize,
}

impl Avc {
    fn read(atom: Atom<'_>) -> Result<Self> {
        ensure!(
            matches!(&atom.kind, b"avc1" | b"avc3"),
            "Unsupported MP4 video codec"
        );
        ensure!(atom.body.len() >= 78, "Invalid MP4 video description");
        let mut dimensions = &atom.body[24..];
        let size = (
            u32::from(short(&mut dimensions)?),
            u32::from(short(&mut dimensions)?),
        );
        ensure!(size.0 != 0 && size.1 != 0, "Invalid MP4 video dimensions");
        let mut config = required(&atom.body[78..], b"avcC")?;
        let header = take(&mut config, 6)?;
        let length_bytes = usize::from(header[4] & 3) + 1;
        ensure!(
            header[0] == 1 && length_bytes != 3,
            "Invalid AVC configuration"
        );
        let sps = header[5] & 31;
        for _ in 0..sps {
            check_parameter_set(&mut config, 7)?;
        }
        let pps = take(&mut config, 1)?[0];
        for _ in 0..pps {
            check_parameter_set(&mut config, 8)?;
        }
        ensure!(
            &atom.kind == b"avc3" || (sps != 0 && pps != 0),
            "Missing AVC parameter sets"
        );
        Ok(Self {
            dimensions: size,
            length_bytes,
        })
    }

    fn check_sample(&self, mut sample: &[u8]) -> Result<()> {
        let mut picture = false;
        while !sample.is_empty() {
            let length = take(&mut sample, self.length_bytes)?
                .iter()
                .fold(0, |value, &byte| (value << 8) | usize::from(byte));
            let unit = take(&mut sample, length)?;
            let header = *unit.first().context("Empty AVC unit")?;
            let kind = header & 31;
            ensure!(
                header & 0x80 == 0 && (1..=23).contains(&kind),
                "Invalid AVC unit"
            );
            picture |= matches!(kind, 1..=5) && unit.len() > 1;
        }
        ensure!(picture, "MP4 sample does not contain an AVC picture");
        Ok(())
    }
}

fn check_parameter_set(data: &mut &[u8], kind: u8) -> Result<()> {
    let len = usize::from(short(data)?);
    let unit = take(data, len)?;
    ensure!(
        unit.len() > 1 && unit[0] & 0x9f == kind,
        "Invalid AVC parameter set"
    );
    Ok(())
}

struct Track<'a> {
    table: &'a [u8],
    descriptions: u32,
    avc: Option<Avc>,
    defaults: Option<(u32, usize)>,
    end: usize,
}

impl<'a> Track<'a> {
    fn read(data: &'a [u8]) -> Result<(u32, Self)> {
        let (version, _, header) = full(required(data, b"tkhd")?, 1, 0x0f)?;
        let (len, offset) = if version == 0 { (80, 8) } else { (92, 16) };
        ensure!(header.len() >= len, "Truncated MP4 track header");
        let id = word(&mut &header[offset..])?;
        ensure!(id != 0, "Invalid MP4 track ID");
        let media = required(data, b"mdia")?;
        check_clock(required(media, b"mdhd")?, 24, 36)?;
        let handler = full(required(media, b"hdlr")?, 0, 0)?.2;
        ensure!(handler.len() >= 20, "Truncated MP4 media handler");
        let info = required(media, b"minf")?;
        let table = required(info, b"stbl")?;
        let refs = required(required(info, b"dinf")?, b"dref")?;
        let mut refs = full(refs, 0, 0)?.2;
        let ref_count = word(&mut refs)?;
        let mut reference_boxes = Boxes::new(refs);
        let mut actual_refs = 0;
        while let Some(reference) = reference_boxes.next()? {
            ensure!(
                &reference.kind == b"url " && full(reference.body, 0, 1)?.1 == 1,
                "MP4 track requires external data"
            );
            actual_refs += 1;
        }
        ensure!(actual_refs == ref_count, "Invalid MP4 data references");
        let mut descriptions_data = full(required(table, b"stsd")?, 0, 0)?.2;
        let descriptions = word(&mut descriptions_data)?;
        let mut boxes = Boxes::new(descriptions_data);
        let mut avc = None;
        let mut actual = 0;
        while let Some(atom) = boxes.next()? {
            let reference = u32::from(short(
                &mut atom.body.get(6..).context("Invalid MP4 description")?,
            )?);
            ensure!(
                (1..=ref_count).contains(&reference),
                "Invalid MP4 sample reference"
            );
            if &handler[4..8] == b"vide" {
                set_once(&mut avc, Avc::read(atom)?)
                    .context("Expected a single MP4 video description")?;
            }
            actual += 1;
        }
        ensure!(
            actual == descriptions && actual != 0,
            "Invalid MP4 sample descriptions"
        );
        Ok((
            id,
            Self {
                table,
                descriptions,
                avc,
                defaults: None,
                end: 0,
            },
        ))
    }

    fn check_chunks(&mut self, media: &Media<'_>) -> Result<()> {
        let mut sizes = full(required(self.table, b"stsz")?, 0, 0)?.2;
        let fixed = word(&mut sizes)? as usize;
        let count = word(&mut sizes)? as usize;
        ensure!(
            Some(sizes.len()) == count.checked_mul(if fixed == 0 { 4 } else { 0 }),
            "Invalid MP4 sample sizes"
        );
        let (_, times) = rows(required(self.table, b"stts")?, 8)?;
        let mut timed = 0u64;
        for row in times.as_chunks::<8>().0 {
            timed += u64::from(word(&mut &row[..4])?);
        }
        ensure!(timed == count as u64, "Inconsistent MP4 sample timing");
        let (offsets, wide_offsets) = match (find(self.table, b"stco")?, find(self.table, b"co64")?)
        {
            (Some(data), None) => (data, false),
            (None, Some(data)) => (data, true),
            _ => bail!("Invalid MP4 chunk offsets"),
        };
        let (chunks, mut offsets) = rows(offsets, if wide_offsets { 8 } else { 4 })?;
        let (_, mapping) = rows(required(self.table, b"stsc")?, 12)?;
        let mut mapping = mapping.as_chunks::<12>().0.iter().peekable();
        let mut next_chunk = 1;
        let mut remaining = count;
        while let Some(row) = mapping.next() {
            let mut row = &row[..];
            let first = word(&mut row)? as usize;
            let samples = word(&mut row)? as usize;
            let description = word(&mut row)?;
            let after = match mapping.peek() {
                Some(next) => word(&mut &next[..4])? as usize,
                None => chunks.checked_add(1).context("Too many MP4 chunks")?,
            };
            ensure!(
                first == next_chunk
                    && first < after
                    && after - 1 <= chunks
                    && samples > 0
                    && description > 0
                    && description <= self.descriptions,
                "Invalid MP4 chunk mapping"
            );
            for _ in first..after {
                ensure!(samples <= remaining, "Inconsistent MP4 chunk sizes");
                let offset = if wide_offsets {
                    usize::try_from(wide(&mut offsets)?)?
                } else {
                    word(&mut offsets)? as usize
                };
                let sizes = if fixed == 0 {
                    SampleSizes::Table {
                        rows: take(&mut sizes, samples * 4)?,
                        stride: 4,
                        offset: 0,
                    }
                } else {
                    SampleSizes::Fixed(fixed)
                };
                self.check_samples(media, offset, samples, sizes)?;
                remaining -= samples;
            }
            next_chunk = after;
        }
        ensure!(
            remaining == 0 && offsets.is_empty(),
            "Missing MP4 chunk mapping"
        );
        Ok(())
    }

    fn check_samples(
        &mut self,
        media: &Media<'_>,
        start: usize,
        count: usize,
        sizes: SampleSizes<'_>,
    ) -> Result<usize> {
        ensure!(
            start >= self.end && count > 0,
            "Invalid or overlapping MP4 samples"
        );
        let length = match sizes {
            SampleSizes::Fixed(size) if size > 0 => count
                .checked_mul(size)
                .context("Invalid MP4 sample length")?,
            SampleSizes::Fixed(_) => bail!("Empty MP4 sample"),
            SampleSizes::Table { .. } => (0..count).try_fold(0usize, |total, index| {
                total
                    .checked_add(sizes.at(index)?)
                    .context("Invalid MP4 sample length")
            })?,
        };
        let end = start
            .checked_add(length)
            .context("Invalid MP4 sample offset")?;
        let mut bytes = media.get(start, end)?;
        if let Some(avc) = self.avc {
            for index in 0..count {
                avc.check_sample(take(&mut bytes, sizes.at(index)?)?)?;
            }
        }
        self.end = end;
        Ok(end)
    }
}

#[derive(Clone, Copy)]
enum SampleSizes<'a> {
    Fixed(usize),
    Table {
        rows: &'a [u8],
        stride: usize,
        offset: usize,
    },
}

impl SampleSizes<'_> {
    fn at(self, index: usize) -> Result<usize> {
        let size = match self {
            Self::Fixed(size) => size,
            Self::Table {
                rows,
                stride,
                offset,
            } => word(&mut &rows[index * stride + offset..])? as usize,
        };
        ensure!(size != 0, "Empty MP4 sample");
        Ok(size)
    }
}

fn rows(data: &[u8], stride: usize) -> Result<(usize, &[u8])> {
    let mut table = full(data, 0, 0)?.2;
    let count = word(&mut table)? as usize;
    ensure!(
        count.checked_mul(stride) == Some(table.len()),
        "Invalid MP4 sample table length"
    );
    Ok((count, table))
}

fn check_fragment(
    atom: Atom<'_>,
    tracks: &mut BTreeMap<u32, Track<'_>>,
    media: &Media<'_>,
    last_sequence: &mut Option<u32>,
) -> Result<()> {
    let mut header = full(required(atom.body, b"mfhd")?, 0, 0)?.2;
    let sequence = word(&mut header)?;
    ensure!(
        header.is_empty() && last_sequence.is_none_or(|previous| previous < sequence),
        "Invalid MP4 fragment sequence"
    );
    *last_sequence = Some(sequence);
    let mut boxes = Boxes::new(atom.body);
    let mut end = atom.start;
    let mut has_track = false;
    while let Some(traf) = boxes.next()? {
        if &traf.kind != b"traf" {
            continue;
        }
        has_track = true;
        let (_, flags, mut header) = full(required(traf.body, b"tfhd")?, 0, 0x03003b)?;
        let track = tracks
            .get_mut(&word(&mut header)?)
            .context("Unknown MP4 fragment track")?;
        let (mut description, mut size) = track.defaults.context("Missing MP4 track defaults")?;
        let base = if flags & 1 != 0 {
            usize::try_from(wide(&mut header)?)?
        } else if flags & 0x020000 != 0 {
            atom.start
        } else {
            // 未指定偏移基准时，采用前一轨的数据结束位置。
            end
        };
        if flags & 2 != 0 {
            description = word(&mut header)?;
        }
        if flags & 8 != 0 {
            take(&mut header, 4)?;
        }
        if flags & 0x10 != 0 {
            size = word(&mut header)? as usize;
        }
        if flags & 0x20 != 0 {
            take(&mut header, 4)?;
        }
        ensure!(
            header.is_empty() && (1..=track.descriptions).contains(&description),
            "Invalid MP4 fragment track header"
        );
        end = base;
        let mut runs = Boxes::new(traf.body);
        let mut has_samples = false;
        while let Some(run) = runs.next()? {
            if &run.kind != b"trun" {
                continue;
            }
            let (_, flags, mut table) = full(run.body, 1, 0x0f05)?;
            let count = word(&mut table)? as usize;
            let start = if flags & 1 == 0 {
                end
            } else {
                let offset = word(&mut table)? as i32;
                base.checked_add_signed(offset as isize)
                    .context("Invalid MP4 fragment offset")?
            };
            if flags & 4 != 0 {
                take(&mut table, 4)?;
            }
            let stride = (flags & 0x0f00).count_ones() as usize * 4;
            ensure!(
                count.checked_mul(stride) == Some(table.len()),
                "Invalid MP4 fragment sample table length"
            );
            if count == 0 {
                continue;
            }
            let sizes = if flags & 0x0200 != 0 {
                SampleSizes::Table {
                    rows: table,
                    stride,
                    offset: usize::from(flags & 0x0100 != 0) * 4,
                }
            } else {
                SampleSizes::Fixed(size)
            };
            end = track.check_samples(media, start, count, sizes)?;
            has_samples = true;
        }
        ensure!(
            has_samples == (flags & 0x010000 == 0),
            "Invalid MP4 fragment sample count"
        );
    }
    ensure!(has_track, "Missing MP4 fragment track");
    Ok(())
}

// ffmpeg 合成的 32 × 24、4 帧、无声纯色 MP4，测试时不需要 ffmpeg。
#[cfg(test)]
pub fn sample() -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(concat!(
        "AAAAIGZ0eXBpc29tAAACAGlzb21pc28yYXZjMW1wNDEAAAMSbW9vdgAAAGxtdmhkAAAAAAAAAAAAAAAAAAAD6AAAB9AAAQAA",
        "AQAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "AAAAAgAAAmF0cmFrAAAAXHRraGQAAAADAAAAAAAAAAAAAAABAAAAAAAAB9AAAAAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAA",
        "AAAAAAABAAAAAAAAAAAAAAAAAABAAAAAACAAAAAYAAAAAAAkZWR0cwAAABxlbHN0AAAAAAAAAAEAAAfQAAAAAAABAAAAAAHZ",
        "bWRpYQAAACBtZGhkAAAAAAAAAAAAAAAAAABAAAAAgABVxAAAAAAALWhkbHIAAAAAAAAAAHZpZGUAAAAAAAAAAAAAAABWaWRl",
        "b0hhbmRsZXIAAAABhG1pbmYAAAAUdm1oZAAAAAEAAAAAAAAAAAAAACRkaW5mAAAAHGRyZWYAAAAAAAAAAQAAAAx1cmwgAAAA",
        "AQAAAURzdGJsAAAAuHN0c2QAAAAAAAAAAQAAAKhhdmMxAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAACAAGABIAAAASAAAAAAA",
        "AAABDExhdmMgbGlieDI2NAAAAAAAAAAAAAAAAAAAAAAAAAAAGP//AAAALmF2Y0MBQsAK/+EAF2dCwAraJflwEQAAAwABAAAD",
        "AAQPEiagAQAEaM4PyAAAABBwYXNwAAAAAQAAAAEAAAAUYnRydAAAAAAAAAEYAAAAAAAAABhzdHRzAAAAAAAAAAEAAAAEAAAg",
        "AAAAABhzdHNzAAAAAAAAAAIAAAABAAAAAwAAABxzdHNjAAAAAAAAAAEAAAABAAAABAAAAAEAAAAkc3RzegAAAAAAAAAAAAAA",
        "BAAAABgAAAAKAAAAGgAAAAoAAAAUc3RjbwAAAAAAAAABAAADQgAAAD11ZHRhAAAANW1ldGEAAAAAAAAAIWhkbHIAAAAAAAAA",
        "AG1kaXJhcHBsAAAAAAAAAAAAAAAACGlsc3QAAAAIZnJlZQAAAE5tZGF0AAAAFGWIhDoRigACOLHAAEGiOAAVk668AAAABkGa",
        "IBKiwAAAABZliIIDKEYoAAqvxwABFqjgACA7J114AAAABkGaIBKiwA==",
    )).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn fragmented_sample() -> Vec<u8> {
        // 与 sample 相同的画面，输出时启用了 empty_moov、default_base_moof 和 global_sidx。
        base64::engine::general_purpose::STANDARD.decode(concat!(
            "AAAAHGZ0eXBpc281AAACAGlzbzVpc282bXA0MQAAAsJtb292AAAAbG12aGQAAAAAAAAAAAAAAAAAAAPoAAAAAAABAAABAAAA",
            "AAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAC",
            "AAAB6XRyYWsAAABcdGtoZAAAAAMAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAA",
            "AAEAAAAAAAAAAAAAAAAAAEAAAAAAIAAAABgAAAAAAYVtZGlhAAAAIG1kaGQAAAAAAAAAAAAAAAAAAEAAAAAAAFXEAAAAAAAt",
            "aGRscgAAAAAAAAAAdmlkZQAAAAAAAAAAAAAAAFZpZGVvSGFuZGxlcgAAAAEwbWluZgAAABR2bWhkAAAAAQAAAAAAAAAAAAAA",
            "JGRpbmYAAAAcZHJlZgAAAAAAAAABAAAADHVybCAAAAABAAAA8HN0YmwAAACkc3RzZAAAAAAAAAABAAAAlGF2YzEAAAAAAAAA",
            "AQAAAAAAAAAAAAAAAAAAAAAAIAAYAEgAAABIAAAAAAAAAAEMTGF2YyBsaWJ4MjY0AAAAAAAAAAAAAAAAAAAAAAAAAAAY//8A",
            "AAAuYXZjQwFCwAr/4QAXZ0LACtol+XARAAADAAEAAAMABA8SJqABAARozg/IAAAAEHBhc3AAAAABAAAAAQAAABBzdHRzAAAA",
            "AAAAAAAAAAAQc3RzYwAAAAAAAAAAAAAAFHN0c3oAAAAAAAAAAAAAAAAAAAAQc3RjbwAAAAAAAAAAAAAAKG12ZXgAAAAgdHJl",
            "eAAAAAAAAAABAAAAAQAAAAAAAAAAAAAAAAAAAD11ZHRhAAAANW1ldGEAAAAAAAAAIWhkbHIAAAAAAAAAAG1kaXJhcHBsAAAA",
            "AAAAAAAAAAAACGlsc3QAAABAc2lkeAEAAAAAAAABAABAAAAAAAAAAAAAAAAAAAAAAAAAAAACAAAAmgAAQACAAAAAAAAAnAAA",
            "QACAAAAAAAAAcG1vb2YAAAAQbWZoZAAAAAAAAAABAAAAWHRyYWYAAAAcdGZoZAACADgAAAABAAAgAAAAABgBAQAAAAAAFHRm",
            "ZHQBAAAAAAAAAAAAAAAAAAAgdHJ1bgAAAgUAAAACAAAAeAIAAAAAAAAYAAAACgAAACptZGF0AAAAFGWIhDoRigACOLHAAEGi",
            "OAAVk668AAAABkGaIBKiwAAAAHBtb29mAAAAEG1maGQAAAAAAAAAAgAAAFh0cmFmAAAAHHRmaGQAAgA4AAAAAQAAIAAAAAAa",
            "AQEAAAAAABR0ZmR0AQAAAAAAAAAAAEAAAAAAIHRydW4AAAIFAAAAAgAAAHgCAAAAAAAAGgAAAAoAAAAsbWRhdAAAABZliIID",
            "KEYoAAqvxwABFqjgACA7J114AAAABkGaIBKiwAAAAFZtZnJhAAAAPnRmcmEBAAAAAAAAAQAAAAAAAAACAAAAAAAAAAAAAAAA",
            "AAADHgEBAQAAAAAAAEAAAAAAAAAAA7gBAQEAAAAQbWZybwAAAAAAAABW",
        )).unwrap()
    }

    fn offset(data: &[u8], tag: &[u8; 4]) -> usize {
        data.windows(4).position(|value| value == tag).unwrap()
    }

    #[test]
    fn validates_progressive_and_fragmented_avc() {
        for bytes in [sample(), fragmented_sample()] {
            assert_eq!(dimensions(&bytes).unwrap(), (32, 24));
            validate(&bytes, 32, 24).unwrap();
            assert!(validate(&bytes, 24, 32).is_err());
            assert!(dimensions(&bytes[..bytes.len() - 1]).is_err());
        }
    }

    #[test]
    fn rejects_missing_indexed_fragment() {
        let bytes = fragmented_sample();
        let mut atoms = Boxes::new(&bytes);
        while let Some(atom) = atoms.next().unwrap() {
            if &atom.kind == b"mdat" {
                assert!(dimensions(&bytes[..atom.end]).is_err());
                return;
            }
        }
        panic!("Missing test fixture mdat");
    }

    #[test]
    fn rejects_nonvideo_and_invalid_sample_data() {
        let mut no_video = sample();
        let handler = offset(&no_video, b"vide");
        no_video[handler..handler + 4].copy_from_slice(b"soun");
        assert!(dimensions(&no_video).is_err());
        assert!(dimensions(b"<html>access denied</html>").is_err());

        for mut bytes in [sample(), fragmented_sample()] {
            let payload = offset(&bytes, b"mdat") + 4;
            bytes[payload..payload + 4].fill(0xff);
            assert!(dimensions(&bytes).is_err());
        }
    }

    #[test]
    fn rejects_samples_pointing_outside_media_data() {
        let mut bytes = sample();
        let first_offset = offset(&bytes, b"stco") + 12;
        bytes[first_offset..first_offset + 4].fill(0);
        assert!(dimensions(&bytes).is_err());

        let mut bytes = fragmented_sample();
        let data_offset = offset(&bytes, b"trun") + 12;
        bytes[data_offset..data_offset + 4].fill(0);
        assert!(dimensions(&bytes).is_err());
    }
}
