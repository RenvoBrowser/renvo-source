/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Renvo: unione di flussi MP4 frammentati (fMP4/CMAF) per le Media Source Extensions.
//!
//! I siti come YouTube mandano audio e video in due SourceBuffer separati, ognuno con la sua
//! intestazione (`ftyp` + `moov`) e i suoi frammenti (`moof` + `mdat`). Il lettore GStreamer di
//! Servo legge un solo flusso, quindi qui le due tracce diventano un unico fMP4: un `moov` con
//! entrambe le `trak` (numerate 1 e 2) e i frammenti delle due tracce in ordine di tempo.
//! I frammenti non si ricodificano: cambiano solo i numeri di traccia dentro le scatole.

/// Una traccia di un SourceBuffer: intestazione, frammenti completi e byte in attesa.
#[derive(Default)]
pub struct Track {
    pending: Vec<u8>,
    init: Option<Init>,
    /// `moof` letto ma ancora senza il suo `mdat`.
    open_moof: Option<Vec<u8>>,
    pub fragments: Vec<Fragment>,
    /// Spostamento dei tempi chiesto dalla pagina (SourceBuffer.timestampOffset), in secondi.
    pub timestamp_offset: f64,
    /// L'intestazione è cambiata dopo la prima (cambio di qualità): il lettore va ricreato.
    pub init_changed: bool,
}

struct Init {
    ftyp: Option<Vec<u8>>,
    mvhd: Vec<u8>,
    trak: Vec<u8>,
    trex: Option<Vec<u8>>,
    timescale: u32,
    default_duration: u32,
}

#[derive(Clone)]
pub struct Fragment {
    /// Inizio e fine in secondi (tempo di decodifica del primo e dopo l'ultimo campione).
    pub start: f64,
    pub end: f64,
    /// `moof` + `mdat`, con il numero di traccia ancora quello originale.
    data: Vec<u8>,
    /// Il primo campione è un fotogramma chiave: da qui il lettore può ripartire.
    pub sync: bool,
}

#[derive(Debug, PartialEq)]
pub enum AppendError {
    /// Scatola malformata o frammento prima dell'intestazione.
    Parse(&'static str),
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8)
        .map(|s| u64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

fn put32(b: &mut [u8], at: usize, v: u32) {
    if let Some(s) = b.get_mut(at..at + 4) {
        s.copy_from_slice(&v.to_be_bytes());
    }
}

/// Le scatole contenute in `b[start..end]`: (tipo, inizio, lunghezza totale, inizio contenuto).
fn children(b: &[u8], start: usize, end: usize) -> Vec<([u8; 4], usize, usize, usize)> {
    let mut out = Vec::new();
    let mut at = start;
    while at + 8 <= end {
        let Some(size32) = be32(b, at) else { break };
        let kind = [b[at + 4], b[at + 5], b[at + 6], b[at + 7]];
        let (size, header) = match size32 {
            1 => match be64(b, at + 8) {
                Some(s) => (s as usize, 16),
                None => break,
            },
            0 => (end - at, 8),
            s => (s as usize, 8),
        };
        if size < header || at + size > end {
            break;
        }
        out.push((kind, at, size, at + header));
        at += size;
    }
    out
}

fn find(b: &[u8], start: usize, end: usize, kind: &[u8; 4]) -> Option<(usize, usize, usize)> {
    children(b, start, end)
        .into_iter()
        .find(|c| &c.0 == kind)
        .map(|(_, at, size, body)| (at, size, body))
}

/// Cerca lungo un percorso di scatole annidate, es. `[b"mdia", b"mdhd"]`.
fn find_path(b: &[u8], start: usize, end: usize, path: &[&[u8; 4]]) -> Option<(usize, usize, usize)> {
    let mut range = (start, end);
    let mut found = None;
    for kind in path {
        let (at, size, body) = find(b, range.0, range.1, kind)?;
        found = Some((at, size, body));
        range = (body, at + size);
    }
    found
}

fn make_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    out
}

impl Track {
    pub fn has_init(&self) -> bool {
        self.init.is_some()
    }

    /// Aggiunge byte arrivati con appendBuffer(). Le scatole incomplete restano in attesa del
    /// prossimo pezzo. Restituisce i frammenti aggiunti.
    pub fn append(&mut self, data: &[u8]) -> Result<Vec<Fragment>, AppendError> {
        self.pending.extend_from_slice(data);
        let mut added = Vec::new();
        let mut consumed = 0;
        let buf = std::mem::take(&mut self.pending);
        for (kind, at, size, body) in children(&buf, 0, buf.len()) {
            let whole = &buf[at..at + size];
            match &kind {
                b"ftyp" => {
                    let init = self.init.get_or_insert_with(|| Init::empty());
                    init.ftyp = Some(whole.to_vec());
                },
                b"moov" => {
                    let ftyp = self.init.as_ref().and_then(|i| i.ftyp.clone());
                    let mut init = Init::parse(&buf, at, size, body)?;
                    init.ftyp = ftyp;
                    if self.init.as_ref().is_some_and(|old| !old.trak.is_empty() && old.trak != init.trak) ||
                        (self.init.is_none() && !self.fragments.is_empty())
                    {
                        self.init_changed = true;
                    }
                    self.init = Some(init);
                },
                b"moof" => self.open_moof = Some(whole.to_vec()),
                b"mdat" => {
                    if let Some(moof) = self.open_moof.take() {
                        let pieces = self.fragment(moof, whole)?;
                        if let (Some(first), Some(last)) = (pieces.first(), pieces.last()) {
                            // Lo stesso tratto riscritto (es. altra qualità): sostituisce il vecchio.
                            let (start, end) = (first.start, last.end);
                            self.fragments
                                .retain(|f| f.end <= start + 0.01 || f.start >= end - 0.01);
                        }
                        added.extend(pieces.iter().cloned());
                        self.fragments.extend(pieces);
                    }
                },
                // styp, sidx, emsg, prft, free…: non servono al lettore.
                _ => {},
            }
            consumed = at + size;
        }
        self.pending = buf[consumed..].to_vec();
        // Frammenti in ordine di tempo: un append può riscrivere un tratto già presente.
        self.fragments.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(added)
    }

    /// Un `moof` + `mdat` diventa una serie di frammenti brevi (al più PIECE secondi).
    /// I siti mandano spesso pezzi da 5-10 s per traccia: passati interi, GStreamer riempie
    /// la coda di una traccia prima di vedere l'altra e si ferma. Tratti brevi e alternati no.
    fn fragment(&self, moof: Vec<u8>, mdat: &[u8]) -> Result<Vec<Fragment>, AppendError> {
        const PIECE: f64 = 0.5;
        let init = self.init.as_ref().ok_or(AppendError::Parse("frammento prima dell'intestazione"))?;
        let (traf_at, traf_size, traf_body) =
            find(&moof, 8, moof.len(), b"traf").ok_or(AppendError::Parse("moof senza traf"))?;
        let traf_end = traf_at + traf_size;
        let mut start_units: u64 = 0;
        if let Some((at, _, _)) = find(&moof, traf_body, traf_end, b"tfdt") {
            start_units = if moof[at + 8] == 1 {
                be64(&moof, at + 12).unwrap_or(0)
            } else {
                be32(&moof, at + 12).unwrap_or(0) as u64
            };
        }
        let trex = init.trex.as_deref().unwrap_or(&[]);
        let mut default_duration = init.default_duration;
        let mut default_size = be32(trex, 24).unwrap_or(0);
        let mut default_flags = be32(trex, 28).unwrap_or(0);
        let mut track_id = 1;
        let mut sdi = None;
        let mut base_absolute = false;
        if let Some((at, _, _)) = find(&moof, traf_body, traf_end, b"tfhd") {
            let flags = be32(&moof, at + 8).unwrap_or(0) & 0x00ff_ffff;
            track_id = be32(&moof, at + 12).unwrap_or(1);
            let mut p = at + 16;
            if flags & 0x01 != 0 {
                base_absolute = true;
                p += 8;
            }
            if flags & 0x02 != 0 {
                sdi = be32(&moof, p);
                p += 4;
            }
            if flags & 0x08 != 0 {
                default_duration = be32(&moof, p).unwrap_or(default_duration);
                p += 4;
            }
            if flags & 0x10 != 0 {
                default_size = be32(&moof, p).unwrap_or(default_size);
                p += 4;
            }
            if flags & 0x20 != 0 {
                default_flags = be32(&moof, p).unwrap_or(default_flags);
            }
        }

        // Campioni: (durata, dimensione, flag, scarto di composizione, posizione nei byte).
        let mdat_payload = moof.len() + 8;
        let combined_len = moof.len() + mdat.len();
        let mut samples: Vec<(u32, u32, u32, i32, usize)> = Vec::new();
        let mut next_data = mdat_payload;
        for (kind, at, _, _) in children(&moof, traf_body, traf_end) {
            if &kind != b"trun" {
                continue;
            }
            let version = moof[at + 8];
            let flags = be32(&moof, at + 8).unwrap_or(0) & 0x00ff_ffff;
            let count = be32(&moof, at + 12).unwrap_or(0) as usize;
            let mut p = at + 16;
            if flags & 0x01 != 0 {
                let offset = be32(&moof, p).unwrap_or(0) as i32;
                next_data = offset.max(0) as usize;
                p += 4;
            }
            let mut first_flags = None;
            if flags & 0x04 != 0 {
                first_flags = be32(&moof, p);
                p += 4;
            }
            for i in 0..count.min(100_000) {
                let mut field = || {
                    let v = be32(&moof, p);
                    p += 4;
                    v
                };
                let duration = if flags & 0x100 != 0 { field().unwrap_or(0) } else { default_duration };
                let size = if flags & 0x200 != 0 { field().unwrap_or(0) } else { default_size };
                let mut sample_flags = if flags & 0x400 != 0 { field().unwrap_or(0) } else { default_flags };
                if i == 0 && flags & 0x400 == 0 {
                    if let Some(f) = first_flags {
                        sample_flags = f;
                    }
                }
                let cts = if flags & 0x800 != 0 {
                    let v = field().unwrap_or(0);
                    if version == 0 { v.min(i32::MAX as u32) as i32 } else { v as i32 }
                } else {
                    0
                };
                samples.push((duration, size, sample_flags, cts, next_data));
                next_data += size as usize;
            }
        }
        let scale = init.timescale.max(1) as f64;
        let whole = |moof: Vec<u8>| {
            let total: u64 = samples.iter().map(|s| s.0 as u64).sum();
            let start = start_units as f64 / scale + self.timestamp_offset;
            let mut data = moof;
            data.extend_from_slice(mdat);
            Fragment { start, end: start + total as f64 / scale, data, sync: true }
        };
        // Casi che non si sanno spezzare: si passa il frammento così com'è.
        if base_absolute ||
            samples.is_empty() ||
            samples.iter().any(|s| s.4 < mdat_payload || s.4 + s.1 as usize > combined_len)
        {
            return Ok(vec![whole(moof)]);
        }
        let byte_at = |pos: usize| -> &[u8] {
            let rel = pos - moof.len();
            &mdat[rel..]
        };

        let piece_units = (PIECE * scale) as u64;
        let mut out = Vec::new();
        let mut at_units = start_units;
        let mut i = 0;
        while i < samples.len() {
            let first = i;
            let mut units = 0u64;
            while i < samples.len() && (i == first || units < piece_units) {
                units += samples[i].0 as u64;
                i += 1;
            }
            let group = &samples[first..i];
            // trun v1 con tutti i campi per campione.
            let mut trun = vec![0u8; 12];
            trun[0] = 1;
            put32(&mut trun, 0, 0x0100_0f01);
            put32(&mut trun, 4, group.len() as u32);
            let mut payload = Vec::new();
            for &(duration, size, sample_flags, cts, pos) in group {
                trun.extend_from_slice(&duration.to_be_bytes());
                trun.extend_from_slice(&size.to_be_bytes());
                trun.extend_from_slice(&sample_flags.to_be_bytes());
                trun.extend_from_slice(&cts.to_be_bytes());
                payload.extend_from_slice(&byte_at(pos)[..size as usize]);
            }
            let mut tfhd = vec![0u8; 8];
            let tfhd_flags = 0x0002_0000 | if sdi.is_some() { 0x02 } else { 0 };
            put32(&mut tfhd, 0, tfhd_flags);
            put32(&mut tfhd, 4, track_id);
            if let Some(index) = sdi {
                tfhd.extend_from_slice(&index.to_be_bytes());
            }
            let mut tfdt = vec![0u8; 12];
            tfdt[0] = 1;
            tfdt[4..12].copy_from_slice(&at_units.to_be_bytes());
            let mfhd = find(&moof, 8, moof.len(), b"mfhd")
                .map(|(a, sz, _)| moof[a..a + sz].to_vec())
                .unwrap_or_else(|| make_box(b"mfhd", &[0u8; 8]));
            let trun_box_len = trun.len() + 8;
            let mut traf = make_box(b"tfhd", &tfhd);
            traf.extend_from_slice(&make_box(b"tfdt", &tfdt));
            let trun_at_in_traf = traf.len() + 8;
            traf.extend_from_slice(&make_box(b"trun", &trun));
            let mut moof_body = mfhd;
            let traf_at_in_moof = moof_body.len() + 8;
            moof_body.extend_from_slice(&make_box(b"traf", &traf));
            let mut piece = make_box(b"moof", &moof_body);
            // data_offset: dall'inizio del moof ai dati, subito dopo l'intestazione di mdat.
            let data_offset = piece.len() + 8;
            let trun_at = traf_at_in_moof + trun_at_in_traf;
            debug_assert!(trun_at + trun_box_len <= piece.len());
            put32(&mut piece, trun_at + 16, data_offset as u32);
            piece.extend_from_slice(&make_box(b"mdat", &payload));
            let start = at_units as f64 / scale + self.timestamp_offset;
            out.push(Fragment {
                start,
                end: start + units as f64 / scale,
                data: piece,
                // sample_is_non_sync_sample (bit 16): assente = fotogramma chiave.
                sync: group[0].2 & 0x0001_0000 == 0,
            });
            at_units += units;
        }
        Ok(out)
    }

    /// Tratti di tempo coperti dai frammenti (SourceBuffer.buffered). Buchi sotto i 0,2 s si
    /// uniscono, come fanno i browser.
    pub fn buffered(&self) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        for f in &self.fragments {
            match out.last_mut() {
                Some(last) if f.start <= last.1 + 0.2 => last.1 = last.1.max(f.end),
                _ => out.push((f.start, f.end)),
            }
        }
        out
    }

    /// SourceBuffer.remove(start, end): toglie i frammenti interamente dentro il tratto.
    pub fn remove(&mut self, start: f64, end: f64) {
        self.fragments.retain(|f| f.start < start || f.end > end);
    }

    /// SourceBuffer.abort() e cambio di qualità: si scartano i byte a metà.
    pub fn reset_parser(&mut self) {
        self.pending.clear();
        self.open_moof = None;
    }
}

impl Init {
    fn empty() -> Init {
        Init {
            ftyp: None,
            mvhd: Vec::new(),
            trak: Vec::new(),
            trex: None,
            timescale: 1000,
            default_duration: 0,
        }
    }

    fn parse(b: &[u8], at: usize, size: usize, body: usize) -> Result<Init, AppendError> {
        let end = at + size;
        let (mvhd_at, mvhd_size, _) = find(b, body, end, b"mvhd").ok_or(AppendError::Parse("moov senza mvhd"))?;
        let (trak_at, trak_size, trak_body) =
            find(b, body, end, b"trak").ok_or(AppendError::Parse("moov senza trak"))?;
        let trak_end = trak_at + trak_size;
        let (mdhd_at, _, _) = find_path(b, trak_body, trak_end, &[b"mdia", b"mdhd"])
            .ok_or(AppendError::Parse("trak senza mdhd"))?;
        let timescale = if b[mdhd_at + 8] == 1 {
            be32(b, mdhd_at + 28)
        } else {
            be32(b, mdhd_at + 20)
        }
        .unwrap_or(1000);
        let trex = find_path(b, body, end, &[b"mvex", b"trex"]).map(|(t_at, t_size, _)| b[t_at..t_at + t_size].to_vec());
        let default_duration = trex.as_ref().and_then(|t| be32(t, 20)).unwrap_or(0);
        Ok(Init {
            ftyp: None,
            mvhd: b[mvhd_at..mvhd_at + mvhd_size].to_vec(),
            trak: b[trak_at..trak_end].to_vec(),
            trex,
            timescale,
            default_duration,
        })
    }
}

/// Riscrive il numero di traccia in una `trak` (tkhd) già copiata.
fn renumber_trak(trak: &mut [u8], id: u32) {
    if let Some((at, _, _)) = find(trak, 8, trak.len(), b"tkhd") {
        let offset = if trak[at + 8] == 1 { at + 28 } else { at + 20 };
        put32(trak, offset, id);
    }
}

/// Scala dei tempi di un `mvhd` intero (intestazione compresa).
fn mvhd_timescale(mvhd: &[u8]) -> Option<u32> {
    let at = if *mvhd.get(8)? == 1 { 28 } else { 20 };
    be32(mvhd, at).filter(|&t| t > 0)
}

/// Le durate di `tkhd` ed `elst` sono nella scala del filmato da cui viene la traccia:
/// nell'intestazione unita vanno riportate alla scala del nuovo `mvhd`.
fn rescale_trak(trak: &mut [u8], from: u32, to: u32) {
    if from == to || from == 0 {
        return;
    }
    let scale = |v: u64| (v as u128 * to as u128 / from as u128) as u64;
    if let Some((at, _, _)) = find(trak, 8, trak.len(), b"tkhd") {
        if trak[at + 8] == 1 {
            if let Some(v) = be64(trak, at + 36) {
                trak[at + 36..at + 44].copy_from_slice(&scale(v).to_be_bytes());
            }
        } else if let Some(v) = be32(trak, at + 28) {
            put32(trak, at + 28, scale(v as u64).min(u32::MAX as u64) as u32);
        }
    }
    let Some((_, _, body)) = find_path(trak, 8, trak.len(), &[b"edts", b"elst"]) else {
        return;
    };
    let version = trak[body];
    let count = be32(trak, body + 4).unwrap_or(0) as usize;
    let entry = if version == 1 { 20 } else { 12 };
    for i in 0..count.min(64) {
        let at = body + 8 + i * entry;
        if at + entry > trak.len() {
            break;
        }
        if version == 1 {
            if let Some(v) = be64(trak, at) {
                trak[at..at + 8].copy_from_slice(&scale(v).to_be_bytes());
            }
        } else if let Some(v) = be32(trak, at) {
            put32(trak, at, scale(v as u64).min(u32::MAX as u64) as u32);
        }
    }
}

/// Riscrive il numero di traccia nel `tfhd` di un frammento (`moof` + `mdat`).
fn renumber_fragment(data: &mut [u8], id: u32) {
    let Some((moof_at, moof_size, moof_body)) = find(data, 0, data.len(), b"moof") else {
        return;
    };
    let tfhds: Vec<usize> = children(data, moof_body, moof_at + moof_size)
        .into_iter()
        .filter(|c| &c.0 == b"traf")
        .filter_map(|(_, at, size, body)| find(data, body, at + size, b"tfhd").map(|t| t.0))
        .collect();
    for at in tfhds {
        put32(data, at + 12, id);
    }
}

/// Intestazione unica per le tracce date (in ordine: diventano 1, 2…).
pub fn combined_init(tracks: &[&Track]) -> Option<Vec<u8>> {
    let inits: Vec<&Init> = tracks.iter().filter_map(|t| t.init.as_ref()).collect();
    if inits.is_empty() || inits.len() != tracks.len() {
        return None;
    }
    let ftyp = inits
        .iter()
        .find_map(|i| i.ftyp.clone())
        .unwrap_or_else(|| make_box(b"ftyp", b"isom\0\0\x02\0isomiso6mp41"));
    let mut mvhd = inits[0].mvhd.clone();
    // next_track_ID: ultimo campo di mvhd.
    let len = mvhd.len();
    put32(&mut mvhd, len - 4, inits.len() as u32 + 1);
    let mut moov_body = mvhd;
    let mut mvex_body = Vec::new();
    for (index, init) in inits.iter().enumerate() {
        let id = index as u32 + 1;
        let mut trak = init.trak.clone();
        renumber_trak(&mut trak, id);
        if let (Some(from), Some(to)) = (mvhd_timescale(&init.mvhd), mvhd_timescale(&inits[0].mvhd)) {
            rescale_trak(&mut trak, from, to);
        }
        moov_body.extend_from_slice(&trak);
        let mut trex = init.trex.clone().unwrap_or_else(|| {
            let mut body = vec![0u8; 24];
            put32(&mut body, 8, 1);
            make_box(b"trex", &body)
        });
        put32(&mut trex, 12, id);
        mvex_body.extend_from_slice(&trex);
    }
    moov_body.extend_from_slice(&make_box(b"mvex", &mvex_body));
    let mut out = ftyp;
    out.extend_from_slice(&make_box(b"moov", &moov_body));
    Some(out)
}

/// Frammenti delle tracce dal tempo `from` in poi, in ordine di tempo e già rinumerati.
/// Per ogni traccia si parte dall'ultimo frammento che inizia prima di `from`, così il
/// lettore ha subito un fotogramma chiave da cui decodificare.
pub fn fragments_from(tracks: &[&Track], from: f64) -> Vec<(f64, Vec<u8>)> {
    let mut out = Vec::new();
    for (index, track) in tracks.iter().enumerate() {
        let first = track
            .fragments
            .iter()
            .rposition(|f| f.sync && f.start <= from + 1e-6)
            .unwrap_or(0);
        for fragment in &track.fragments[first..] {
            out.push((fragment.start, renumbered(fragment, index as u32 + 1)));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Frammenti di una traccia dal tempo `from` in poi (dal fotogramma chiave precedente),
/// come (inizio, fine, byte) con il numero `id` nella traccia unita.
pub fn track_fragments_from(track: &Track, id: u32, from: f64) -> Vec<(f64, f64, Vec<u8>)> {
    let first = track
        .fragments
        .iter()
        .rposition(|f| f.sync && f.start <= from + 1e-6)
        .unwrap_or(0);
    track.fragments[first..]
        .iter()
        .map(|f| (f.start, f.end, renumbered(f, id)))
        .collect()
}

/// Un frammento pronto da passare al lettore, con il numero della traccia unita.
pub fn renumbered(fragment: &Fragment, id: u32) -> Vec<u8> {
    let mut data = fragment.data.clone();
    renumber_fragment(&mut data, id);
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scatole_e_tempi() {
        // ftyp + moov minimo con mdhd a 1000 tick/s, poi un frammento da 2 s.
        let mdhd = make_box(b"mdhd", &{
            let mut b = vec![0u8; 24];
            put32(&mut b, 12, 1000);
            b
        });
        let trak = make_box(b"trak", &[make_box(b"tkhd", &[0u8; 84]), make_box(b"mdia", &mdhd)].concat());
        let moov = make_box(b"moov", &[make_box(b"mvhd", &[0u8; 100]), trak].concat());
        let tfdt = make_box(b"tfdt", &{
            let mut b = vec![0u8; 8];
            put32(&mut b, 4, 4000);
            b
        });
        let tfhd = make_box(b"tfhd", &{
            let mut b = vec![0u8; 12];
            put32(&mut b, 0, 0x08);
            put32(&mut b, 4, 7);
            put32(&mut b, 8, 500);
            b
        });
        let trun = make_box(b"trun", &{
            let mut b = vec![0u8; 8];
            put32(&mut b, 4, 4);
            b
        });
        let moof = make_box(b"moof", &make_box(b"traf", &[tfhd, tfdt, trun].concat()));
        let all = [make_box(b"ftyp", b"iso6"), moov, moof, make_box(b"mdat", b"xx")].concat();
        let mut track = Track::default();
        // a pezzi, come può arrivare da appendBuffer
        track.append(&all[..30]).unwrap();
        track.append(&all[30..]).unwrap();
        // 4 campioni da 0,5 s: diventano 4 frammenti brevi.
        assert_eq!(track.fragments.len(), 4);
        assert_eq!(track.buffered(), vec![(4.0, 6.0)]);
        let out = renumbered(&track.fragments[0], 2);
        let (at, _, _) = find_path(&out, 0, out.len(), &[b"moof", b"traf", b"tfhd"]).unwrap();
        assert_eq!(be32(&out, at + 12), Some(2));
        assert!(combined_init(&[&track]).is_some());
    }
}
