use crate::config::MAX_MDX_ITEM_SIZE;
use crate::elog;
use crate::error::{AnyResult, Context, NomResult};
use crate::reader::MDXSource;
use crate::util;

use std::collections::HashMap;
use std::convert::TryInto;
use std::fs::{File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;

use crate::dictionary::MAX_FILE_BYTES;
use adler::Adler32;
use chrono::{DateTime, Local};
use encoding_rs::Encoding;
use indicatif::ProgressBar;
use nom::number::streaming::{be_u32, le_u32};
use nom::{cond, count, do_parse, map_res, pair, regex, take, take_until, tuple};
use ripemd128::{Digest, Ripemd128};
#[cfg(feature = "database")]
use sqlx::postgres::PgPoolOptions;

#[derive(PartialEq)]
pub enum ParseOption {
    OnlyHeader,
}

#[derive(Debug)]
struct MDXInfo {
    version: u32,
    encoding: String,
    integersz: u32,
    encid: u32,
}

#[derive(Debug, Default)]
pub struct MDXDict {
    pub header: HashMap<String, String>,
    pub entries: Vec<(String, String)>,
}

/// Resolve MDict's standalone entry aliases for lookup; conversion keeps the original source records.
pub(crate) fn lookup_entries(entries: Vec<(String, String)>) -> Vec<(String, Arc<str>)> {
    let mut records: Vec<_> = entries
        .into_iter()
        .map(|(key, body)| (key, Arc::<str>::from(body)))
        .collect();
    let keys: HashMap<_, _> = records
        .iter()
        .enumerate()
        .map(|(i, (key, _))| (key.clone(), i))
        .collect();
    for i in 0..records.len() {
        let mut target = i;
        let mut visited = std::collections::HashSet::new();
        while let Some(link) = records[target].1.trim().strip_prefix("@@@LINK=") {
            let Some(&next) = keys.get(&util::normalize_word(link)) else {
                break;
            };
            if !visited.insert(target) {
                break;
            }
            target = next;
        }
        if target != i && !records[target].1.trim().starts_with("@@@LINK=") {
            records[i].1 = Arc::clone(&records[target].1);
        }
    }
    records
}

fn read_key_record<'a>(data: &'a [u8], info: &MDXInfo) -> AnyResult<(&'a [u8], u64, &'a [u8])> {
    let width = info.integersz as usize;
    let offset = data.get(..width).context("Truncated MDX record offset")?;
    let text = &data[width..];
    let unit = if info.encoding == "UTF-16" { 2 } else { 1 };
    let end = text
        .chunks_exact(unit)
        .position(|chunk| chunk.iter().all(|b| *b == 0))
        .context("MDX word has no null terminator")?
        * unit;
    Ok((
        &text[end + unit..],
        bytes_to_u64(offset, true),
        &text[..end],
    ))
}

fn bytes_to_u64(buf: &[u8], be: bool) -> u64 {
    let start = 0;
    let end = if buf.len() > 8 { 8 } else { buf.len() };
    let mut value = 0u64;
    for i in start..end {
        let byte = if be { buf[i] } else { buf[end - 1 - i] };
        value = (value << 8) | { byte as u64 };
    }
    value
}

fn mdx_decrypt(mut cipher: Vec<u8>, key: Vec<u8>) -> AnyResult<Vec<u8>> {
    let mut previous = 0x36;
    for i in 0..cipher.len() {
        let (mut cipher_char, key_char) = (cipher[i] as usize, key[i % key.len()] as usize);
        cipher_char = (cipher_char >> 4 | cipher_char << 4) & 0xFF;
        cipher_char = cipher_char ^ previous ^ (i & 0xFF) ^ key_char;
        previous = cipher[i] as usize;
        cipher[i] = cipher_char as u8;
    }
    Ok(cipher)
}

fn mdx_decode(mdxinfo: &MDXInfo, buffer: &[u8]) -> AnyResult<String> {
    let encoding =
        Encoding::for_label(mdxinfo.encoding.as_bytes()).context("Unsupported MDX encoding")?;
    let (text, _, malformed) = encoding.decode(buffer);
    anyhow::ensure!(
        !malformed,
        "Invalid text in MDX encoding {}",
        mdxinfo.encoding
    );
    Ok(text.trim_end_matches('\0').to_owned())
}

impl MDXInfo {
    fn new(meta: &HashMap<String, String>) -> AnyResult<Self> {
        let version: f64 = if let Some(version) = meta.get("GeneratedByEngineVersion") {
            version
                .parse()
                .context(elog!("Cannot parse version: {}", version))?
        } else {
            return Err(elog!("[!] No engine version"));
        };
        anyhow::ensure!(
            (1.0..3.0).contains(&version),
            "Unsupported MDX engine version {version}"
        );
        let version = (version * 10.0) as u32;

        let integersz = if version < 20 { 4 } else { 8 };

        let encoding = match meta
            .get("Encoding")
            .map(|s| s.to_ascii_uppercase())
            .as_deref()
        {
            Some("UTF-16LE" | "UTF-16" | "UTF16") => "UTF-16".to_owned(),
            Some("GBK" | "GB2312") => "GB18030".to_owned(),
            Some(s) if !s.is_empty() => s.to_owned(),
            _ => "UTF-8".to_owned(),
        };

        let encid = if let Some(encid) = meta.get("Encrypted") {
            match encid.as_str() {
                "Yes" | "yes" => 1,
                "No" | "no" => 0,
                _ => {
                    if let Ok(encid) = encid.parse::<u32>() {
                        encid
                    } else {
                        0
                    }
                }
            }
        } else {
            0
        };

        anyhow::ensure!(matches!(encid, 0 | 2), "Unsupported MDX encryption {encid}");
        Ok(MDXInfo {
            version,
            encoding,
            integersz,
            encid,
        })
    }
}

struct MdxPacket<'a> {
    packtype: u32,
    adler32: u32,
    data: &'a [u8],
    remain: &'a [u8],
}

impl<'a> MdxPacket<'a> {
    fn new(buf: &'a [u8], packetsz: u64) -> AnyResult<Self> {
        anyhow::ensure!(
            (8..=buf.len() as u64).contains(&packetsz),
            "Invalid MDX packet length"
        );
        let r: NomResult<_> = tuple!(buf, le_u32, take!(4), take!(packetsz - 8));
        let (remain, (packtype, adler32buf, data)) = r.context(elog!("parse mdx packet header"))?;
        let adler32 = u32::from_be_bytes(
            adler32buf
                .try_into()
                .context(elog!("failed to get adler32"))?,
        );
        Ok(MdxPacket {
            packtype,
            adler32,
            data,
            remain,
        })
    }
    fn unpack(&self, size: u64) -> AnyResult<Vec<u8>> {
        anyhow::ensure!(size <= MAX_FILE_BYTES, "MDX block exceeds size limit");
        let data = match self.packtype {
            0 => self.data.to_vec(),
            1 => minilzo_rs::LZO::init()?.decompress_safe(self.data, size as usize)?,
            2 => {
                let mut data = Vec::new();
                flate2::read::ZlibDecoder::new(self.data)
                    .take(size + 1)
                    .read_to_end(&mut data)?;
                data
            }
            tag => anyhow::bail!("Unknown MDX compression {tag}"),
        };
        anyhow::ensure!(data.len() as u64 == size, "MDX block length mismatch");
        let mut adler = Adler32::new();
        adler.write_slice(&data);
        anyhow::ensure!(
            adler.checksum() == self.adler32,
            "MDX block checksum mismatch"
        );
        Ok(data)
    }
}

// parse_mdx will parse mdx file into list of (word, meaning) pair, all words are space trimed and
// converted into lowercase.
pub fn parse_mdx(mdxpath: &str, option: Option<ParseOption>) -> AnyResult<MDXDict> {
    let mut entries = Vec::new();
    let header = records(Path::new(mdxpath), option, false, |key, body, info| {
        entries.push((util::normalize_word(key), mdx_decode(info, body)?));
        Ok(())
    })?;
    Ok(MDXDict { header, entries })
}

pub(crate) fn read_mdd(path: &Path, mut visit: impl FnMut(String, &[u8])) -> AnyResult<()> {
    records(path, None, true, |key, body, _| {
        visit(key, body);
        Ok(())
    })?;
    Ok(())
}

fn records(
    path: &Path,
    option: Option<ParseOption>,
    binary: bool,
    mut visit: impl FnMut(String, &[u8], &MDXInfo) -> AnyResult<()>,
) -> AnyResult<HashMap<String, String>> {
    let mut buf = Vec::new();
    File::open(path)
        .with_context(|| format!("Cannot open {}", path.display()))?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut buf)
        .context("Cannot read MDict file")?;

    anyhow::ensure!(
        buf.len() as u64 <= MAX_FILE_BYTES && buf.len() >= 8,
        "Invalid MDX length"
    );
    anyhow::ensure!(
        u32::from_be_bytes(buf[..4].try_into()?) as usize <= buf.len() - 8,
        "Invalid MDX header length"
    );
    log::info!("[+] Parse header ...");
    let mdict_header: NomResult<_> = do_parse!(&buf[..],
        size: be_u32 >>
        meta: map_res!(take!(size + 4),
            |x: &[u8]| -> AnyResult<HashMap<String, String>> {
                let (metabuf, adler32buf) = x.split_at(x.len() - 4);

                let mut adler = Adler32::new();
                adler.write_slice(metabuf);
                let meta_adler32_want = adler.checksum();
                let meta_adler32_give = u32::from_le_bytes(adler32buf.try_into()?);

                if  meta_adler32_give != meta_adler32_want {
                    return Err(elog!("[x] Want adler32 sum is {:#x} but given {:#x}", meta_adler32_want, meta_adler32_give));
                }

                let metabuf: Vec<u16> = metabuf.chunks_exact(2).map(|a| u16::from_le_bytes([a[0], a[1]])).collect();
                let metastr = String::from_utf16(&metabuf[..])
                    .context(elog!("failed to get metastr"))?
                    .replace("\x00", "");
                let metare = regex::Regex::new(r#"\s{1}(\w+)="(.*?)""#)
                    .context(elog!("regex error"))?;
                let mut meta = HashMap::new();
                for attr in metare.captures_iter(metastr.as_str()) {
                    meta.insert(attr[1].to_string(), attr[2].to_string());
                }

                Ok(meta)
            }
        ) >> ( meta )
    );
    let (buf, mut meta) = mdict_header?;
    if option == Some(ParseOption::OnlyHeader) {
        return Ok(meta);
    }
    let mut info = MDXInfo::new(&meta)?;
    if binary {
        info.encoding = "UTF-16".into();
    }
    let mdxinfo = &info;

    log::info!("[+] Parse words ...");
    // words: Vec<(word_text: String, meaning_offset: u64)>
    let words: NomResult<Vec<(String, u64)>> = do_parse!(buf,
        // layout: tuple(
        //     word_info_size: u64,
        //     word_block_size: u64,
        //     word_block_count: u64,
        //     word_count: u64,
        // )
        layout: map_res!(take!(if mdxinfo.version < 20 { 16usize } else { 44usize }),
            |x: &[u8]| -> AnyResult<(u64, u64, u64, u64, u64)> {
                if mdxinfo.encid == 1 {
                    return Err(elog!("words layout is encrypted by the creator"));
                }

                let layoutbuf = if mdxinfo.version < 20 {
                    x
                } else {
                    let (layoutbuf, adler32buf) = x.split_at(x.len() - 4);
                    let mut adler = Adler32::new();
                    adler.write_slice(layoutbuf);
                    if adler.checksum() != u32::from_be_bytes(
                        adler32buf.try_into().context(elog!("convert to bytes failed"))?
                    ) {
                        return Err(elog!("wrong words layout adler32 checksum"));
                    }
                    layoutbuf
                };

                let layout: NomResult<_> = do_parse!(layoutbuf,
                    word_block_count: take!(mdxinfo.integersz) >>
                    word_count: take!(mdxinfo.integersz) >>
                    word_info_unpack_size: cond!(mdxinfo.version >= 20, take!(mdxinfo.integersz)) >>
                    word_info_size: take!(mdxinfo.integersz) >>
                    word_block_size: take!(mdxinfo.integersz) >> (
                        (
                            bytes_to_u64(word_info_size, true),
                            bytes_to_u64(word_block_size, true),
                            bytes_to_u64(word_block_count, true),
                            bytes_to_u64(word_count, true),
                            word_info_unpack_size.map(|size| bytes_to_u64(size, true)).unwrap_or(0),
                        )
                    )
                );

                let (_, layout) = layout.context(elog!("failed to get words layout"))?;
                Ok(layout)
            }
        ) >>
        // layout.0: word_info_size
        // infos: Vec<block_word_count: u64, packsz: u64, unpacksz: u64>
        infos: map_res!(take!(layout.0 as usize),
            |x: &[u8]| -> AnyResult<Vec<(u64, u64, u64)>> {
                let infos_data = if mdxinfo.version < 20 {
                    x.to_vec()
                } else {
                    let packet = MdxPacket::new(x, x.len() as u64)?;
                    if mdxinfo.encid == 2 {
                        let mut ripemd = Ripemd128::new();
                        ripemd.input(packet.adler32.to_be_bytes());
                        ripemd.input([0x95, 0x36, 0x00, 0x00]);
                        let decoded = mdx_decrypt(packet.data.to_vec(), ripemd.result().to_vec())?;
                        MdxPacket { data: &decoded, ..packet }.unpack(layout.4)?
                    } else {
                        packet.unpack(layout.4)?
                    }
                };

                let mut infosbuf = infos_data.as_slice();
                let mut infos = vec![];

                let get_word_size = |chrcnt| -> u64 {
                    if mdxinfo.version < 20 {
                        if mdxinfo.encoding == "UTF-16" {
                            chrcnt * 2
                        } else {
                            chrcnt
                        }
                    } else {
                        if mdxinfo.encoding == "UTF-16" {
                            (chrcnt + 1) * 2
                        } else {
                            chrcnt + 1
                        }
                    }
                };

                // layout.2: number of word block
                for i in 0..layout.2 {
                    let info: NomResult<_> = do_parse!(&infosbuf[..],
                        block_word_count: take!(mdxinfo.integersz) >>
                        first_word_size: take!(mdxinfo.integersz / 4) >>
                        _first_word: take!(get_word_size(bytes_to_u64(first_word_size, true))) >>
                        last_word_size: take!(mdxinfo.integersz / 4) >>
                        _last_word: take!(get_word_size(bytes_to_u64(last_word_size, true))) >>
                        packsz: take!(mdxinfo.integersz)>>
                        unpacksz: take!(mdxinfo.integersz) >>
                        (
                            {
                                (
                                    bytes_to_u64(block_word_count, true),
                                    bytes_to_u64(packsz, true),
                                    bytes_to_u64(unpacksz, true),
                                )
                            }
                        )
                    );
                    let (remain, info) = info.context(elog!("failed to parse mdx words info"))?;
                    log::trace!("[+] block_word_count[{}] contians {} words", i, info.0);
                    infos.push(info);
                    infosbuf = remain;
                }
                Ok(infos)
            } // lambda
        ) >>
        // layout.1: word_block_size
        words: map_res!(
            take!(layout.1 as usize),
            |mut x: &[u8]| -> AnyResult<Vec<(String, u64)>> {
                let mut words = vec![];
                for i in 0..infos.len() {
                    anyhow::ensure!(!x.is_empty(), "Missing MDX key block");

                    let (block_word_count, packsz, unpacksz) = infos[i];
                    let packet = MdxPacket::new(x, packsz).context(elog!("mdxpacket error"))?;

                    let data = packet.unpack(unpacksz)?;
                    let mut data = &data[..];
                    let mut subwords: Vec<(String, u64)> = vec![];
                    loop {
                        if data.len() == 0 {
                            break;
                        }

                        let (remain, meaning_offset, word_text) = read_key_record(data, &mdxinfo)?;
                        let word_text = mdx_decode(&mdxinfo, word_text)
                            .context(elog!(
                                "failed to decode {:x?} with encode {}",
                                word_text,
                                mdxinfo.encoding
                            ))?;
                        subwords.push((word_text, meaning_offset));
                        data = remain;
                    }
                    log::trace!("[+] word_list[{}] contains {} words", i, subwords.len());
                    anyhow::ensure!(subwords.len() as u64 == block_word_count, "MDX key block count mismatch");
                    words.append(&mut subwords);

                    x = packet.remain;
                }
                anyhow::ensure!(words.len() as u64 == layout.3 && x.is_empty(), "MDX key index mismatch");
                Ok(words)
            }
        ) >>
        (
            words
        )
    ); // words parsing
    let (buf, words) = words.context(elog!("word parsing failed"))?;
    meta.insert("WordCount".to_owned(), words.len().to_string());
    log::info!("[+] Got {} words", words.len());

    log::info!("[+] Parse meanings ...");
    let meanings: NomResult<Vec<u8>> = do_parse!(buf,
        meaning_block_count: take!(mdxinfo.integersz) >>
        _word_count: take!(mdxinfo.integersz)  >>
        _meaning_info_size: take!(mdxinfo.integersz) >>
        meaning_block_size: take!(mdxinfo.integersz) >>
        _bounded: map_res!(take!(0), |_: &[u8]| -> AnyResult<()> {
            anyhow::ensure!(bytes_to_u64(meaning_block_count,true) <= buf.len() as u64 / (2 * mdxinfo.integersz as u64), "Invalid record block count"); Ok(())
        }) >>
        meanings: map_res!(
            tuple!(
                // meanings info of vector of (packsz, unpacksz) with length of meaning_block_count
                count!(
                    pair!(take!(mdxinfo.integersz), take!(mdxinfo.integersz)),
                    bytes_to_u64(meaning_block_count, true) as usize
                ),
                take!(bytes_to_u64(meaning_block_size, true))
            ),
            // Vec<(packsz, unpacksz)>, meaning_block
            |x: (Vec<(&[u8], &[u8])>, &[u8])| -> AnyResult<Vec<u8>> {
                let (infos, mut meaningsbuf) = x;
                let mut meanings: Vec<u8> = vec![];
                for (packsz, unpacksz) in infos {
                    let packsz = bytes_to_u64(packsz, true);
                    let unpacksz = bytes_to_u64(unpacksz, true);
                    let packet = MdxPacket::new(meaningsbuf, packsz as u64)
                        .context(elog!("failed to create MdxPacket"))?;
                    anyhow::ensure!(unpacksz <= MAX_FILE_BYTES - meanings.len() as u64, "MDX records exceed size limit");
                    meanings.extend(packet.unpack(unpacksz)?);
                    meaningsbuf = packet.remain;
                }
                Ok(meanings)
            }
        ) >>
        (
            meanings
        )
    );
    // ignore the remained buffer
    let (_, meanings) = meanings.context(elog!("failed to parse meaning "))?;

    log::info!("[+] Combine words and meanings ...");
    let wordcnt = words.len();
    let bar = ProgressBar::new(wordcnt as u64);
    let mut offsets: Vec<_> = words.iter().map(|(_, offset)| *offset).collect();
    offsets.sort_unstable();
    offsets.dedup();
    for (word, offset) in words {
        bar.inc(1);
        let start = usize::try_from(offset)?;
        let next = offsets.partition_point(|&n| n <= offset);
        let end = offsets
            .get(next)
            .copied()
            .map(usize::try_from)
            .transpose()?
            .unwrap_or(meanings.len());
        let meaning_bytes = meanings
            .get(start..end)
            .context(elog!("Invalid MDX record offsets"))?;
        visit(word, meaning_bytes, mdxinfo)?;
    }
    bar.finish_with_message("Parsing MDict is done");
    Ok(meta)
}

pub fn create_mdx<P: AsRef<Path>>(
    title: &str,
    author: &str,
    description: &str,
    srcpath: P,
    dstpath: P,
) -> AnyResult<()> {
    let dstpath = dstpath.as_ref();
    let mut dstmdx = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(dstpath)
        .context(elog!("Cannot open {:?}", dstpath.display()))?;

    log::info!("[+] Write mdx header ...");
    let mut meta = HashMap::new();
    meta.insert("GeneratedByEngineVersion", "2.0");
    meta.insert("RequiredEngineVersion", "2.0");
    meta.insert("Encrypted", "0");
    meta.insert("Encoding", "UTF-8");
    meta.insert("Format", "Html");
    let now: DateTime<Local> = Local::now();
    let create_date = now.format("%Y-%m-%d %H:%M:%S").to_string();
    meta.insert("CreationDate", &create_date);
    meta.insert("Compact", "No");
    meta.insert("Compat", "No");
    meta.insert("KeyCaseSensitive", "No");
    meta.insert("Description", description);
    meta.insert("Title", title);
    meta.insert("DataSourceFormat", "106");
    meta.insert("StyleSheet", "");
    meta.insert("RegisterBy", author);
    // For the offical Mdict dictionary, field `RegCode` should remain empty
    meta.insert("RegCode", "");

    // Convert meta map to string and encoded as UTF16-LE
    let mut metastr = format!("<Dictionary ");
    for (k, v) in meta.iter() {
        metastr.push_str(format!("{}=\"{}\" ", k, v).as_str());
    }
    metastr.push_str("/>\r\n\x00");
    let mut metabytes = vec![];
    for ch in metastr.encode_utf16() {
        let bytes = ch.to_le_bytes();
        metabytes.push(bytes[0]);
        metabytes.push(bytes[1]);
    }

    let metasz = metabytes.len() as u32;
    let mut adler = Adler32::new();
    adler.write_slice(&metabytes[..]);
    let adler32 = adler.checksum() as u32;
    dstmdx.write(&metasz.to_be_bytes()[..])?;
    for ch in metabytes {
        dstmdx.write(&ch.to_be_bytes()[..])?;
    }
    dstmdx.write(&adler32.to_le_bytes()[..])?;

    // Read MDX source file and sort (word, meaning) by word
    let path = srcpath.as_ref();
    let file = File::open(path).context(elog!("Cannot open {:?}", path.display()))?;
    let mdxsrc = MDXSource::new(file);
    let mut mdxitems: Vec<_> = mdxsrc.collect();
    mdxitems.sort_by_key(|k| k.clone().0);
    // Build offset table which is used to build block
    #[derive(Debug)]
    struct OffsetTable<'a> {
        offset: u64,
        word_text: &'a str,
        word: &'a [u8],
        meaning: &'a [u8],
        meaning_text: &'a str,
    }
    #[derive(Debug)]
    struct OffsetTables<'a> {
        used_for_word: bool,
        counter: usize,
        entries: Vec<OffsetTable<'a>>,
    }
    #[derive(Debug)]
    struct WordInfoEntry {
        block_word_count: u64,
        first_word_size: u16,
        first_word: Vec<u8>,
        last_word_size: u16,
        last_word: Vec<u8>,
        packsz: u64,
        unpacksz: u64,
    }
    #[derive(Debug)]
    struct MeaningInfoEntry {
        packsz: u64,
        unpacksz: u64,
    }
    #[derive(Debug)]
    enum InfoEntry {
        WordInfoEntry(WordInfoEntry),
        MeaningInfoEntry(MeaningInfoEntry),
    }
    #[derive(Debug)]
    struct ValueEntry {
        packtype: u32,
        adler32: u32,
        data: Vec<u8>,
    }
    impl<'a> Iterator for OffsetTables<'a> {
        // Use dyn trait is not a good idea, see https://bennetthardwick.com/blog/dont-use-boxed-trait-objects-for-struct-internals/
        type Item = (InfoEntry, ValueEntry);
        fn next(&mut self) -> Option<Self::Item> {
            let (begidx, mut endidx, mut block_size) = (self.counter as usize, 0usize, 0u32);
            let mut reach_end = true;
            for (i, offtbl) in self.entries.iter().skip(self.counter).enumerate() {
                let itemsz = if self.used_for_word {
                    offtbl.word.len() as u32 + 9
                } else {
                    offtbl.meaning.len() as u32
                };

                if block_size + itemsz > MAX_MDX_ITEM_SIZE as u32 {
                    endidx = self.counter + i;
                    reach_end = false;
                    break;
                }

                if begidx >= endidx {
                    block_size += itemsz;
                }
            }
            if reach_end {
                endidx = self.entries.len();
            }

            if begidx < endidx {
                let mut value_entry = ValueEntry {
                    // no compression
                    packtype: 0u32,
                    adler32: 0u32,
                    data: vec![],
                };
                let mut rawdata = vec![];
                for j in begidx..endidx {
                    let data = if self.used_for_word {
                        // meaning_offset and word_text
                        let mut v = self.entries[j].offset.to_be_bytes().to_vec();
                        v.append(&mut self.entries[j].word.to_vec());
                        v.push(0); // MDX key records end with a null byte.
                        v
                    } else {
                        // meaning_segment
                        let v = self.entries[j].meaning.to_vec();
                        v
                    };
                    rawdata.extend(data);
                }
                let unpacksz = rawdata.len();
                let packsz = rawdata.len() + 8;
                value_entry.data.extend(rawdata);
                value_entry.adler32 = {
                    let mut adler = Adler32::new();
                    adler.write_slice(&value_entry.data[..]);
                    adler.checksum()
                };

                let entry: InfoEntry = if self.used_for_word {
                    InfoEntry::WordInfoEntry(WordInfoEntry {
                        block_word_count: (endidx - begidx) as u64,
                        first_word_size: self.entries[begidx].word.len() as u16,
                        first_word: {
                            let mut v = self.entries[begidx].word.to_vec();
                            v.push(0x00);
                            v
                        },
                        last_word_size: self.entries[endidx - 1].word.len() as u16,
                        last_word: {
                            let mut v = self.entries[endidx - 1].word.to_vec();
                            v.push(0x00);
                            v
                        },
                        packsz: packsz as u64,
                        unpacksz: unpacksz as u64,
                    })
                } else {
                    InfoEntry::MeaningInfoEntry(MeaningInfoEntry {
                        packsz: packsz as u64,
                        unpacksz: unpacksz as u64,
                    })
                };
                self.counter = endidx;
                return Some((entry, value_entry));
            } else {
                self.counter = self.entries.len();
                return None;
            }
        } // next
    }
    let mut word_count = 0u64;
    let mut offtbls = OffsetTables {
        used_for_word: true,
        counter: 0usize,
        entries: vec![],
    };
    let mut offset = 0u64;
    for item in mdxitems.iter() {
        offtbls.entries.push(OffsetTable {
            offset: offset,
            word_text: &item.0,
            word: item.0.as_bytes(),
            meaning: item.1.as_bytes(),
            meaning_text: &item.1,
        });
        word_count += 1;
        offset = offset + item.1.as_bytes().len() as u64;
    }

    enum MDXLayer {
        WordsInfo,
        MeaningsInfo,
        WordsValue,
        MeaningsValue,
    }
    let write_mdx_layer =
        |file: &mut File, offtbls: &mut OffsetTables, layer: MDXLayer| -> AnyResult<(u64, u64)> {
            offtbls.counter = 0;
            match layer {
                MDXLayer::WordsInfo | MDXLayer::WordsValue => {
                    offtbls.used_for_word = true;
                }
                MDXLayer::MeaningsInfo | MDXLayer::MeaningsValue => {
                    offtbls.used_for_word = false;
                }
            }
            let (mut block_count, mut written_size) = (0u64, 0u64);
            while let Some(item) = offtbls.next() {
                block_count += 1;
                match layer {
                    MDXLayer::WordsInfo | MDXLayer::MeaningsInfo => match item.0 {
                        InfoEntry::WordInfoEntry(info) => {
                            written_size += 8
                                + 2
                                + (info.first_word_size + 1) as u64
                                + 2
                                + (info.last_word_size + 1) as u64
                                + 8
                                + 8;
                            file.write(&info.block_word_count.to_be_bytes()[..])?;
                            file.write(&info.first_word_size.to_be_bytes()[..])?;
                            file.write(&info.first_word[..])?;
                            file.write(&info.last_word_size.to_be_bytes()[..])?;
                            file.write(&info.last_word[..])?;
                            file.write(&info.packsz.to_be_bytes()[..])?;
                            file.write(&info.unpacksz.to_be_bytes()[..])?;
                        }
                        InfoEntry::MeaningInfoEntry(info) => {
                            written_size += 8 + 8;
                            file.write(&info.packsz.to_be_bytes()[..])?;
                            file.write(&info.unpacksz.to_be_bytes()[..])?;
                        }
                    },
                    MDXLayer::WordsValue | MDXLayer::MeaningsValue => {
                        written_size += 4 + 4 + item.1.data.len() as u64;
                        file.write(&item.1.packtype.to_be_bytes()[..])?;
                        file.write(&item.1.adler32.to_be_bytes()[..])?;
                        file.write(&item.1.data[..])?;
                    }
                }
            }
            Ok((block_count, written_size))
        };

    log::info!("[+] Write word infos and values...");
    let word_layout_offset = dstmdx.seek(SeekFrom::Current(0))?;
    // layout + adler32 + packtype + adler32
    let hole: Vec<u8> = vec![0; 40 + 4 + 4 + 4];
    dstmdx.write(&hole[..])?;
    let ret = write_mdx_layer(&mut dstmdx, &mut offtbls, MDXLayer::WordsInfo)?;
    let (_word_block_count, word_info_size) = ret;
    let ret = write_mdx_layer(&mut dstmdx, &mut offtbls, MDXLayer::WordsValue)?;
    let (word_block_count, word_block_size) = ret;
    // word infos contain additional packtype and adler32 field
    let word_info_size = 4 + 4 + word_info_size;
    let word_info_unpack_size = word_info_size - 8;

    log::info!("[+] Write layout for words...");
    // calculate adler32 of infos and infos layout
    dstmdx.seek(SeekFrom::Start(word_layout_offset + 40 + 4 + 4 + 4))?;
    let mut reader = BufReader::new(&dstmdx);
    let mut infosbuf = vec![0u8; (word_info_size - 4 - 4) as usize];
    reader
        .read_exact(&mut infosbuf)
        .context(elog!("cannot read infosbuf"))?;
    let mut adler = Adler32::new();
    adler.write_slice(&infosbuf[..]);
    let infosbuf_adler32 = adler.checksum();
    let mut infos_layout_buf = vec![];
    infos_layout_buf.append(&mut word_block_count.to_be_bytes().to_vec());
    infos_layout_buf.append(&mut word_count.to_be_bytes().to_vec());
    infos_layout_buf.append(&mut word_info_unpack_size.to_be_bytes().to_vec());
    infos_layout_buf.append(&mut word_info_size.to_be_bytes().to_vec());
    infos_layout_buf.append(&mut word_block_size.to_be_bytes().to_vec());
    let mut adler = Adler32::new();
    adler.write_slice(&infos_layout_buf[..]);
    let infos_layout_adler32 = adler.checksum();
    // write words infos layout
    dstmdx.seek(SeekFrom::Start(word_layout_offset))?;
    dstmdx.write(&infos_layout_buf[..])?;
    dstmdx.write(&infos_layout_adler32.to_be_bytes()[..])?;
    let packtype: u32 = 0x00;
    dstmdx.write(&packtype.to_be_bytes()[..])?;
    dstmdx.write(&infosbuf_adler32.to_be_bytes()[..])?;

    log::info!("[+] Write meaning info and values...");
    let meaning_layout_offset = word_layout_offset + 40 + 4 + word_info_size + word_block_size;
    dstmdx.seek(SeekFrom::Start(meaning_layout_offset))?;
    let hole: Vec<u8> = vec![0; 32];
    dstmdx.write(&hole[..])?;
    let ret = write_mdx_layer(&mut dstmdx, &mut offtbls, MDXLayer::MeaningsInfo)?;
    let (_meaning_block_count, meaning_info_size) = ret;
    let ret = write_mdx_layer(&mut dstmdx, &mut offtbls, MDXLayer::MeaningsValue)?;
    let (meaning_block_count, meaning_block_size) = ret;

    log::info!("[+] Write layout for meanings ...");
    dstmdx.seek(SeekFrom::Start(meaning_layout_offset))?;
    dstmdx.write(&meaning_block_count.to_be_bytes()[..])?;
    dstmdx.write(&word_count.to_be_bytes()[..])?;
    dstmdx.write(&meaning_info_size.to_be_bytes()[..])?;
    dstmdx.write(&meaning_block_size.to_be_bytes()[..])?;

    Ok(())
}

#[cfg(feature = "database")]
pub async fn save_into_db(dict: Vec<(String, String)>, dburl: &str, table: &str) -> AnyResult<()> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(dburl)
        .await?;
    sqlx::query(
        format!(
            "CREATE TABLE IF NOT EXISTS {} (word TEXT UNIQUE, meaning TEXT)",
            table
        )
        .as_str(),
    )
    .execute(&pool)
    .await?;
    for word_meaing in dict {
        let (word, meaning) = word_meaing;
        sqlx::query(
            format!(
                "INSERT INTO {} (word, meaning) VALUES ($1, $2) ON CONFLICT (word) DO NOTHING",
                table
            )
            .as_str(),
        )
        .bind(word)
        .bind(meaning)
        .execute(&pool)
        .await?;
    }
    let rows: (i64,) = sqlx::query_as(format!("SELECT COUNT(*) from {}", table).as_str())
        .fetch_one(&pool)
        .await?;
    log::info!(
        "[+] The number of record in table {} is: {:?}",
        table,
        rows.0
    );
    Ok(())
}

pub fn write_into_text<P>(dict: &MDXDict, output: P) -> AnyResult<()>
where
    P: AsRef<Path>,
{
    let output = output.as_ref();
    let mut text = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(output)
        .context(elog!("Cannot open {:?}", output.display()))?;
    for (word, meaning) in dict.entries.iter() {
        let word = word.trim();
        // we do not need the messy `^M` character
        let meaning = meaning.replace("\r\n", "\n");
        let item = format!("{}\n{}\n</>\n\n", word, meaning.trim());
        text.write(item.as_bytes())?;
    }

    if let Ok((pdir, stem, _)) = util::parse_path(output) {
        let metafile = pdir.join(stem + ".toml");
        let mut metafile = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(metafile.as_path())
            .context(elog!("Cannot open {:?}", metafile.as_path().display()))?;
        let mut kv = dict.header.iter().collect::<Vec<(&String, &String)>>();
        kv.sort_by(|a, b| a.0.cmp(b.0));
        for (k, v) in kv {
            metafile.write(format!("# {}: {}\n", k.trim(), v.trim()).as_bytes())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn utf16_keys_find_only_aligned_terminators() {
        let info = super::MDXInfo {
            version: 20,
            encoding: "UTF-16".into(),
            integersz: 8,
            encid: 0,
        };
        let mut bytes = 42u64.to_be_bytes().to_vec();
        bytes.extend([b'a', 0, 0, 0]);
        let (remaining, offset, word) = super::read_key_record(&bytes, &info).unwrap();
        assert!(remaining.is_empty());
        assert_eq!(offset, 42);
        assert_eq!(word, [b'a', 0]);
        assert!(super::read_key_record(&bytes[..9], &info).is_err());
    }
    use crate::mdict::parse_mdx;
    // this test is not a real unit-test but only for dirty and quick development
    #[test]
    fn test_parse_mdx() {
        let mdxpath = option_env!("TEST_MDX_FILE");
        if let Some(mdxpath) = mdxpath {
            let dict = parse_mdx(mdxpath, None);
            assert!(dict.is_ok(), "{}:{:?}", "test mdx parsing failed", dict);
        }
    }

    use crate::mdict::create_mdx;
    use std::path::Path;
    #[test]
    fn test_create_mdx() {
        let srcpath = Path::new("test/demo.txt");
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("demo.mdx");
        let dstpath = destination.as_path();
        let r = create_mdx("title", "author", "description", srcpath, dstpath);
        assert!(r.is_ok(), "{}:{:?}", "create mdx failed", r);
    }
}
