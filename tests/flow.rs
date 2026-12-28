// XON/XOFF is consumed by this text-mode sender, outside the guest.
// Keep a bounded number of bytes on the virtual wire. Already queued
// bytes continue to arrive after XOFF, as on a buffered serial adapter.
use super::*;
use model100_core::CPU_CLOCK_HZ;

pub(super) fn start(fixed: Machine) {
    if std::env::var_os("TX_RUN").is_some() {
        return tx_run(&fixed);
    }
    let screens = Path::new("screens.txt")
        .exists()
        .then(|| std::fs::read_to_string("screens.txt").unwrap());
    println!(
        "mode\tstat\tpeer\tqueue\tcase\tbytes\treads\tfull\toverruns\tpeak\tstops\tstarts\twrong_cells\treplies_ok\tbytes_per_sec\tresult"
    );
    if std::env::var_os("OUTBOUND").is_some() {
        return outbound(&fixed);
    }
    if std::env::var_os("DUPLEX").is_some() {
        return duplex(&fixed);
    }
    if std::env::var_os("GTDVI_MARGIN").is_some() {
        for mode in ['a', 's', 'v', 't'] {
            let mut m = fixed.clone();
            connect_stat(&mut m, mode, 9600, false);
            m.set_serial_line(Some(
                SerialLineSettings::new(9600, 8, SerialParity::None, 1).unwrap(),
            ));
            input(&mut m, b" \r");
            for k in [6, 1, 7] {
                fk(&mut m, k);
            }
            // Switch ASCII to CP437. ANSI already defaults to CP437.
            for _ in 0..3 * usize::from(mode != 'a') {
                fk(&mut m, 6);
            }
            press(&mut m, 6, 7);
            run(&mut m, 5_000_000);
            assert_eq!(m.peek_memory(0xf63c), 40);
            local_key(&mut m, '6');
            key(&mut m, 'p');
            key(&mut m, 'e');
            m.printer(0, 0);
            let mut frame = b"X".repeat(39);
            frame.push(0xc4);
            input(&mut m, &frame);
            frame[39] = b'-';
            assert_eq!(m.paper(), frame);
            assert_eq!(m.dvi().unwrap().text()[39], 0xf1);
            println!("PASS {mode} CP437 echo and screen at column 40");
        }
        return;
    }
    if std::env::var_os("GTDVI_TRANSITIONS").is_some() {
        transitions(&fixed);
        return;
    }
    if std::env::var_os("GTDVI_PHASES").is_some() {
        phases(&fixed);
        return;
    }
    if std::env::var_os("GTDVI_MATRIX").is_some() {
        matrix(&fixed);
        return;
    }
    if Path::new("pet-sweep").exists() {
        pet_cases(&fixed, true);
        return;
    }
    if screens.is_none() {
        pet_cases(&fixed, false);
        shared_receive(&fixed);
    }
    for mode in ['a', 'v'] {
        if screens.is_some() && mode != 'a' {
            continue;
        }
        for (baud, enabled) in SERIAL_CASES {
            let stat = serial_stat(baud, enabled);
            let mut m = fixed.clone();
            connect_stat(&mut m, mode, baud, enabled);
            m.set_serial_line(Some(
                SerialLineSettings::new(baud, 8, SerialParity::None, 1).unwrap(),
            ));
            if screens.is_some() && m.peek_memory(0xf63d) != 0 {
                press(&mut m, 6, 5);
                run(&mut m, 1_000_000);
                assert_eq!(m.peek_memory(0xf63d), 0);
            }
            input(&mut m, b"\x1bc");
            expect_output(&mut m, b"");
            assert_eq!(m.peek_memory(0xff42) != 0, enabled, "{stat} flow flag");
            let a = Audit { m, baud, mode };
            if let Some(names) = &screens {
                for name in names.lines() {
                    let wire = std::fs::read(name).unwrap();
                    let golden = std::fs::read(format!("{name}.expected")).unwrap();
                    let (page, reply) = golden.split_at(4000);
                    a.flow_case(stat, name, &wire, reply, page, enabled.then_some(10));
                }
                continue;
            }
            // Positioned reports may drain without stopping. Back-to-back queries
            // generate more reply bytes than input and force a real pause.
            if enabled && baud >= 4800 {
                a.flow_case(
                    stat,
                    "report-burst",
                    &b"\x1b[6n".repeat(80),
                    &b"\x1b[1;1R".repeat(80),
                    &a.m.dvi().unwrap().text(),
                    Some(16),
                );
            }
            let files = (baud == 9600 && !enabled).then(|| a.with_files());
            a.loads(|kind, data, r, c, page, reply| {
                if kind.ends_with("-paced") {
                    return;
                }
                let mut wire = data.to_vec();
                wire.extend_from_slice(b"\x1b[6n");
                let mut expected = reply.to_vec();
                expected.extend_from_slice(format!("\x1b[{r};{c}R").as_bytes());
                if let Some(browser) = &files {
                    browser.flow_case(stat, &format!("files-{kind}"), &wire, &expected, page, None);
                }
                let cases: &[Option<usize>] = if enabled {
                    &[None, Some(1), Some(16), Some(32), Some(1024)]
                } else {
                    &[None]
                };
                for &limit in cases {
                    a.flow_case(stat, kind, &wire, &expected, page, limit);
                }
            });
        }
    }
}

// Exercise both directions of XON/XOFF on the live terminal path.
// Stock scrolling can force pauses. Hardware scrolling may keep up without one.
fn shared_receive(fixed: &Machine) {
    for mode in ['s', 't', 'a', 'v'] {
        let mut m = fixed.clone();
        connect_stat(&mut m, mode, 9600, true);
        m.set_serial_line(Some(
            SerialLineSettings::new(9600, 8, SerialParity::None, 1).unwrap(),
        ));
        input(&mut m, b" \r");
        let mut remote = m.clone();
        input(&mut remote, b"\x13");
        assert_ne!(remote.peek_memory(0xff40), 0);
        key(&mut remote, 'a');
        expect_output(&mut remote, b"");
        input(&mut remote, b"\x11");
        expect_output(&mut remote, b"a");
        assert_eq!(remote.peek_memory(0xff40), 0);

        if matches!(mode, 'a' | 'v') {
            // Both receive loops must decode cursor movement while XOFF
            // holds the reply, then send the original position on XON.
            for files in [false, true] {
                let mut held = m.clone();
                if files {
                    fk(&mut held, 7);
                }
                input(&mut held, b"\x13\x1b[9;12H\x1b[6n\x1b[20;75H");
                expect_output(&mut held, b"");
                assert_eq!(word(&held, 0xf639), 0x4b14);
                input(&mut held, b"\x11");
                expect_output(&mut held, b"\x1b[9;12R");
                if files {
                    // The file picker must keep the LCD until we leave.
                    input(&mut held, &zh(0, 0));
                    panel_has(&held, "Files RAM:");
                    fk(&mut held, 8);
                    input(&mut held, &zh(0, 0));
                    panel_has(&held, "ZMODEM receive request");
                }
            }
        }

        // Protect the label strip so every mode has 24 text rows.
        if m.peek_memory(0xf63d) == 0 {
            press(&mut m, 6, 5);
            run(&mut m, 1_000_000);
        }
        let mut page = m.dvi().unwrap().text();
        page[..24 * 80].fill(b' ');
        let mut wire = Vec::new();
        for row in 0..100 {
            let line = format!("{row:02} ABCDEFGHIJKLMNOPQRST");
            wire.extend_from_slice(line.as_bytes());
            wire.extend_from_slice(b"\r\n");
            if row >= 77 {
                let offset = (row - 77) * 80;
                page[offset..offset + line.len()].copy_from_slice(line.as_bytes());
            }
        }
        wire.push(b'!');
        page[23 * 80] = b'!';
        let mut hw = m.clone();
        hardware(&mut hw);
        let mut held = hw.clone();
        held.hold_cts(true);
        key(&mut held, 'a');
        expect_output(&mut held, b"");
        held.hold_cts(false);
        run(&mut held, 300_000);
        expect_output(&mut held, b"a");
        if matches!(mode, 'a' | 'v') {
            held.hold_cts(true);
            input(&mut held, b"\x1b[9;12H\x1b[6n\x1b[20;75H");
            expect_output(&mut held, b"");
            assert_eq!(word(&held, 0xf639), 0x4b14);
            held.hold_cts(false);
            run(&mut held, 300_000);
            expect_output(&mut held, b"\x1b[9;12R");
        }
        let hw = Audit {
            m: hw,
            baud: 9600,
            mode,
        };
        if matches!(mode, 'a' | 'v') {
            let mut reports = Audit {
                m: hw.m.clone(),
                baud: 9600,
                mode,
            };
            input(&mut reports.m, b"\x1b[H");
            reports.flow_case(
                "88N1H",
                "report-burst",
                &b"\x1b[6n".repeat(80),
                &b"\x1b[1;1R".repeat(80),
                &reports.m.dvi().unwrap().text(),
                Some(16),
            );
        }
        hw.flow_case("88N1H", "short-lines", &wire, &[], &page, Some(16));
        hw.with_files()
            .flow_case("88N1H", "files-short-lines", &wire, &[], &page, Some(16));
        let a = Audit {
            m,
            baud: 9600,
            mode,
        };
        a.flow_case("88N1E", "short-lines", &wire, &[], &page, Some(16));
        a.with_files()
            .flow_case("88N1E", "files-short-lines", &wire, &[], &page, Some(16));
    }
}

// PETSCII consumes XOFF as HOME and XON as DOWN. Start with E to check
// the override, then compare effective D against an F5 change to H.
fn pet_cases(fixed: &Machine, sweep: bool) {
    let recording = sweep && std::env::var_os("GTDVI_RECORD_CHECK").is_some();
    for baud in [2400, 4800, 9600] {
        if sweep && baud != 9600 && !(recording && baud == 4800) {
            continue;
        }
        let mut m = fixed.clone();
        connect_stat(&mut m, 'p', baud, true);
        m.set_serial_line(Some(
            SerialLineSettings::new(baud, 8, SerialParity::None, 1).unwrap(),
        ));
        assert_eq!(m.peek_memory(0xff42), 0);
        assert_eq!(m.dvi().unwrap().columns(), 40);
        panel_has(&m, &format!("{baud}  8N1D"));
        if m.peek_memory(0xf63d) != 0 {
            press(&mut m, 6, 5);
            run(&mut m, 1_000_000);
        }
        input(&mut m, b"\x93");
        if recording {
            if baud == 9600 {
                hardware(&mut m);
            }
            history_toggle(&mut m);
            key(&mut m, '4');
            run(&mut m, 4_000_000);
            assert_eq!(m.peek_memory(0xfd7d), 44);
            for delay in [0, 1543, 3086, 4629] {
                let mut guest = m.clone();
                if delay > 0 {
                    run(&mut guest, delay);
                }
                let a = Audit {
                    m: guest,
                    baud,
                    mode: 'p',
                };
                for width in [5, 10, 15, 20, 25, 30, 35, 40] {
                    a.pet_lines(&format!("rec-w{width}-{delay}"), 180, width);
                }
            }
            continue;
        }
        if sweep {
            let mut hw = m.clone();
            hardware(&mut hw);
            let mut cancel = hw.clone();
            for k in [6, 1, 5] {
                fk(&mut cancel, k);
            }
            panel_has(&cancel, "F5 Flow Off");
            fk(&mut cancel, 8);
            fk(&mut cancel, 8);
            panel_has(&cancel, "8N1H");
            let mut off = hw.clone();
            for k in [6, 1, 5] {
                fk(&mut off, k);
            }
            press(&mut off, 6, 7);
            run(&mut off, 3_000_000);
            panel_has(&off, "8N1D");
            assert!(!off.rts_paused());
            let mut modes = hw.clone();
            for k in [6, 1, 5, 2, 5] {
                fk(&mut modes, k);
            }
            panel_has(&modes, "F5 Flow XON/XOFF");
            press(&mut modes, 6, 7);
            run(&mut modes, 3_000_000);
            panel_has(&modes, "8N1E");
            assert_ne!(modes.peek_memory(0xff42), 0);
            hardware(&mut modes);
            quit_terminal(&mut modes);
            let a = Audit {
                m: hw.clone(),
                baud,
                mode: 'p',
            };
            a.with_files().pet_lines("files-w5", 180, 5);
            for delay in [0, 1543, 3086, 4629] {
                let mut h = hw.clone();
                if delay > 0 {
                    run(&mut h, delay);
                }
                let h = Audit {
                    m: h,
                    baud,
                    mode: 'p',
                };
                let mut guest = m.clone();
                if delay > 0 {
                    run(&mut guest, delay);
                }
                let a = Audit {
                    m: guest,
                    baud,
                    mode: 'p',
                };
                for width in [5, 10, 15, 20, 25, 30, 35, 40] {
                    let name = format!("w{width}-d{delay}");
                    a.pet_lines(&name, 180, width);
                    h.pet_lines(&name, 180, width);
                }
            }
            quit_terminal(&mut m);
            assert_ne!(m.peek_memory(0xff42), 0);
            continue;
        }
        let a = Audit { m, baud, mode: 'p' };
        for kind in ["plain", "mixed", "graphics"] {
            let mut wire = Vec::new();
            let mut page = vec![b' '; 40 * 25];
            match kind {
                "plain" => {
                    for i in 0..880 {
                        wire.push(b'A' + (i % 26) as u8);
                    }
                    page[..880].copy_from_slice(&wire);
                }
                "mixed" => {
                    wire.push(0x0e);
                    wire.extend(b"ABC\xc1\xc2\xc3 ".repeat(120));
                    page[..840].copy_from_slice(&b"abcABC ".repeat(120));
                }
                "graphics" => {
                    wire.extend(b"\xb0\xc0\xae\x7d\xad\x60\xbd ".repeat(110));
                    page[..880].copy_from_slice(&b"\xf0\xf1\xf2\xf5\xf6\xf1\xf7 ".repeat(110));
                }
                _ => unreachable!(),
            }
            a.pet_case(kind, wire, page);
        }
        a.pet_lines("lines", 70, 35);
        if baud == 9600 {
            let browser = a.with_files();
            browser.pet_lines("files-lines", 70, 35);
            // A finite burst that needs over 128 display slots on the stock DVI.
            browser.pet_lines("files-burst", 180, 13);
            a.pet_lines("long", 350, 35);
            a.pet_lines("narrow", 200, 30);
            a.pet_lines("wrap", 300, 40);
            a.pet_lines("short", 180, 25);
        }
        let mut m = a.m;
        quit_terminal(&mut m);
        assert_ne!(m.peek_memory(0xff42), 0);
    }
}

impl Audit {
    fn with_files(&self) -> Self {
        let mut m = self.m.clone();
        fk(&mut m, 7);
        panel_has(&m, "Files RAM:");
        Self {
            m,
            baud: self.baud,
            mode: self.mode,
        }
    }

    fn pet_case(&self, kind: &str, mut wire: Vec<u8>, mut page: Vec<u8>) {
        // A unique final mark also provides a completion signal without DSR.
        wire.extend_from_slice(b"\x13\x11#");
        page[40] = b'#';
        if self.m.peek_memory(0xf6df) == b'H' {
            self.flow_case("88N1H", kind, &wire, &[], &page, Some(16));
            if kind.ends_with("-d0") && (kind.starts_with("w5-") || kind.starts_with("w10-")) {
                for limit in [Some(1), Some(32), None] {
                    self.flow_case("88N1H", kind, &wire, &[], &page, limit);
                }
            }
        } else {
            self.flow_case(serial_stat(self.baud, false), kind, &wire, &[], &page, None);
        }
    }

    fn pet_lines(&self, kind: &str, count: usize, width: usize) {
        // At column 40 the DVI wraps even the last line, leaving row 25 blank.
        let visible = if width == 40 { 24 } else { 25 };
        let mut page = vec![b' '; 40 * 25];
        let mut wire = Vec::new();
        for i in 0..count {
            let line = format!("{:02} ABCDEFGHABCDEFGHABCDEFGHABCDEFGHABCDEFGH", i % 100);
            let line = &line.as_bytes()[..width];
            wire.extend_from_slice(line);
            if width < 40 && i + 1 < count {
                wire.push(13);
            }
            if i >= count - visible {
                let offset = (i - (count - visible)) * 40;
                page[offset..offset + width].copy_from_slice(line);
            }
        }
        self.pet_case(kind, wire, page);
    }

    fn flow_case(
        &self,
        stat: &str,
        kind: &str,
        wire: &[u8],
        expected: &[u8],
        page: &[u8],
        limit: Option<usize>,
    ) {
        let hardware = stat.ends_with('H');
        let obey = limit.is_some();
        let queue = limit.unwrap_or(1);
        let mut m = self.m.clone();
        let mode = self.mode;
        let (reads, lost, full) = m.audit_counts();
        let capacity = m.serial_input_space();
        let mut answer = Vec::new();
        let mut buf = [0; 64];
        let mut pos = 0;
        let (mut stops, mut starts, mut peak) = (0, 0, 0);
        let mut paused = false;
        let start = m.cycles();
        let mut complete = None;
        let mut drained = None;
        while m.cycles() - start < 30 * CPU_CLOCK_HZ as u128 {
            if !obey || !paused {
                let queued = capacity - m.serial_input_space();
                let end = wire.len().min(pos + queue.saturating_sub(queued));
                pos += m.receive_serial(&wire[pos..end]);
            }
            if std::env::var_os("DUPLEX").is_some() {
                let age = (m.cycles() - start) * 1000 / CPU_CLOCK_HZ as u128;
                let down = (300..370).contains(&age);
                if kind.starts_with("phase-key") {
                    for (x, y) in [(8, 0), (8, 2), (3, 1)] {
                        m.set_key(MatrixKey::new(x, y).unwrap(), down);
                    }
                } else {
                    m.set_key(MatrixKey::new(6, 4).unwrap(), down);
                }
            }
            // Poll about five times per 9600-baud character.
            run(&mut m, 512);
            peak = peak.max(m.peek_memory(0xff86));
            let n = m.read_serial(&mut buf);
            if hardware {
                let stop = m.rts_paused();
                if stop != paused {
                    if stop {
                        stops += 1;
                    } else {
                        starts += 1;
                    }
                    paused = stop;
                }
                answer.extend_from_slice(&buf[..n]);
            } else {
                for &ch in &buf[..n] {
                    match ch {
                        0x13 => {
                            stops += 1;
                            paused = true;
                        }
                        0x11 => {
                            starts += 1;
                            paused = false;
                        }
                        _ => answer.push(ch),
                    }
                }
            }
            if pos == wire.len() && !m.serial_input_pending() {
                if complete.is_none()
                    && answer.as_slice() == expected
                    && !paused
                    && (!kind.ends_with("short-lines")
                        || (word(&m, 0xf639) == 0x0218 && m.dvi().unwrap().text()[23 * 80] == b'!'))
                    && (!(kind.ends_with("-common") || kind.ends_with("-extended"))
                        || (word(&m, 0xf639) == 0x0218
                            && m.dvi().unwrap().text()[23 * m.dvi().unwrap().columns() as usize]
                                == b'!'))
                    && (!kind.starts_with("phase-") || {
                        let pet = matches!(mode, 'p' | 'm');
                        let i = if pet { 24 * 40 } else { 23 * 80 };
                        word(&m, 0xf639) == if pet { 0x219 } else { 0x218 }
                            && m.dvi().unwrap().text()[i] == b'!'
                    })
                    && (kind.starts_with("phase-")
                        || mode != 'p'
                        || (word(&m, 0xf639) == 0x0202 && m.dvi().unwrap().text()[40] == b'#'))
                {
                    complete = Some(m.cycles() - start);
                }
                // A full ALTLCD page can take over half a second to display
                // on the stock DVI. Start the settling interval only after
                // both queues empty. The overall 30-second limit still applies.
                if m.peek_memory(0xff86) != 0 || m.display_pending() != 0 {
                    drained = None;
                    continue;
                }
                let since = *drained.get_or_insert(m.cycles());
                if m.cycles() - since > 1_250_000 {
                    break;
                }
            }
        }
        let (nr, nl, nf) = m.audit_counts();
        // Count each wrong cell once, even when both glyph and style differ.
        let dvi = m.dvi().unwrap();
        let text = dvi.text();
        let (chars, styles) = page.split_at(text.len());
        let attrs = dvi.audit_attributes();
        assert!(styles.is_empty() || styles.len() == attrs.len());
        let errors = (0..text.len())
            .filter(|&i| text[i] != chars[i] || (!styles.is_empty() && attrs[i] != styles[i]))
            .count();
        if !styles.is_empty() && Path::new("frames").is_dir() {
            std::fs::write(format!("frames/{stat}-{kind}"), dvi.framebuffer()).unwrap();
        }
        if let Some(case) = kind.strip_prefix("rec-w") {
            let width = case.split('-').next().unwrap().parse::<usize>().unwrap();
            let scrolled = if width == 40 { 156 } else { 155 };
            assert_eq!(m.peek_memory(H_COUNT), 19);
            let head = m.peek_memory(0xfcf7) as usize;
            let table = word(&m, 0xfcfe);
            for row in 0..25 {
                let ptr = word(&m, table + 2 * row as u16);
                for col in 0..40 {
                    assert_eq!(m.peek_memory(ptr + col as u16), text[row * 40 + col]);
                    let attr = m.peek_memory(ptr + 80 + (col / 8) as u16);
                    assert_eq!(
                        (attr >> (7 - col % 8)) & 1,
                        (attrs[row * 40 + col] >> 1) & 1
                    );
                }
            }
            for i in 0..19 {
                let slot = 25 + (head - 25 + i) % 19;
                let ptr = word(&m, table + 2 * slot as u16);
                let line = format!(
                    "{:02} ABCDEFGHABCDEFGHABCDEFGHABCDEFGHABCDEFGH",
                    (scrolled - 19 + i) % 100
                );
                for (j, &byte) in line.as_bytes()[..width].iter().enumerate() {
                    assert_eq!(m.peek_memory(ptr + j as u16), byte);
                    assert_eq!(m.peek_memory(ptr + 40 + j as u16), byte);
                }
            }
        }
        let rate = complete
            .filter(|_| nf == full && nl == lost)
            .map(|t| format!("{:.1}", wire.len() as f64 * CPU_CLOCK_HZ as f64 / t as f64))
            .unwrap_or_else(|| "-".into());
        let ok = errors == 0
            && answer.as_slice() == expected
            && nr - reads == wire.len() as u64
            && nl == lost
            && nf == full
            && !paused
            && starts == stops
            && complete.is_some();
        assert_eq!(pos, wire.len(), "sender stalled during {kind}");
        assert_eq!(m.peek_memory(0xff86), 0, "ROM queue did not drain");
        assert_eq!(m.display_pending(), 0, "DVI queue did not drain");
        assert_eq!(
            nr - reads + nf - full + nl - lost,
            wire.len() as u64,
            "unaccounted input"
        );
        // Keep ignored pauses, very large queues and the heavier raw
        // 9600 workloads diagnostic. All built-in 4800 cases must drain.
        let raw = stat.ends_with('D');
        if raw {
            assert_eq!(
                stops + starts,
                0,
                "{mode} {stat} {kind} unexpected flow control"
            );
        }
        let raw_load = raw
            && styles.is_empty()
            && (self.baud == 4800
                || kind.starts_with("files-")
                || (mode == 'p' && kind != "short" && !Path::new("pet-sweep").exists())
                || matches!(
                    kind,
                    "plain"
                        | "mixed"
                        | "graphics"
                        | "redraw"
                        | "erase"
                        | "editor"
                        | "CP437-high"
                        | "reports"
                ));
        if std::env::var_os("DUPLEX").is_some() {
            if obey {
                assert!(ok, "{mode} {stat} {kind} duplex error");
            }
        } else if hardware {
            if obey && queue <= 32 {
                assert!(
                    ok,
                    "{mode} {stat} {kind} lost {} full {} errors {errors} peak {peak}",
                    nl - lost,
                    nf - full
                );
            }
        } else if self.baud == 2400 || raw_load || (obey && queue <= 32) {
            assert!(ok, "{mode} {stat} {kind} queue {queue}");
            // The ROM stops on the byte after 40. DSR can pause earlier
            // to leave space for a complete reply.
            if obey && (peak > 40 || kind == "report-burst") {
                assert!(stops > 0, "{mode} {stat} {kind} missing XOFF");
            } else if obey
                && matches!(
                    kind,
                    "plain" | "PRELOGAD.ANS" | "short-lines" | "files-short-lines"
                )
            {
                assert_eq!(stops, 0, "unexpected pause below the XOFF threshold");
            }
        }
        println!(
            "{mode}\t{stat}\t{}\t{queue}\t{kind}\t{}\t{}\t{}\t{}\t{peak}\t{stops}\t{starts}\t{errors}\t{}\t{rate}\t{}",
            if obey { "obey" } else { "ignore" },
            wire.len(),
            nr - reads,
            nf - full,
            nl - lost,
            answer.as_slice() == expected,
            if ok { "PASS" } else { "DIFF" }
        );
    }
}

// Exercise all receive encodings and widths through the Mode panel.
fn matrix(fixed: &Machine) {
    for mode in ['a', 's', 'v', 't'] {
        let def = if mode == 'a' { 0 } else { 1 };
        let mut root = fixed.clone();
        connect_stat(&mut root, mode, 9600, false);
        root.set_serial_line(Some(
            SerialLineSettings::new(9600, 8, SerialParity::None, 1).unwrap(),
        ));
        input(&mut root, b" \r");
        if root.peek_memory(0xf63d) == 0 {
            press(&mut root, 6, 5);
            run(&mut root, 1_000_000);
        }
        for width in [80usize, 40] {
            for enc in 0..4 {
                let name = ["CP437", "ASCII", "M100", "UTF-8"][enc];
                eprintln!("{mode} {width} {name}");
                let mut m = root.clone();
                fk(&mut m, 6);
                fk(&mut m, 1);
                for _ in 0..(enc + 4 - def) % 4 {
                    fk(&mut m, 6);
                }
                if width == 40 {
                    fk(&mut m, 7);
                }
                panel_has(&m, name);
                panel_has(&m, &format!("Width {width}"));
                press(&mut m, 6, 7);
                run(&mut m, 3_000_000);
                assert_eq!(m.peek_memory(0xfd34), enc as u8);
                assert_eq!(m.dvi().unwrap().columns(), width);
                assert_eq!(m.peek_memory(0xf63c) as usize, width);
                if m.peek_memory(0xf63d) == 0 {
                    press(&mut m, 6, 5);
                    run(&mut m, 1_000_000);
                }
                assert_ne!(m.peek_memory(0xf63d), 0);
                if mode == 'v' || mode == 'a' {
                    let mut clip = m.clone();
                    input(&mut clip, b"\x1b[4;99H\x1b[6n");
                    expect_output(&mut clip, format!("\x1b[4;{width}R").as_bytes());
                    input(&mut clip, b"Xy");
                    assert_eq!(clip.dvi().unwrap().text()[4 * width - 1], b'X');
                    assert_eq!(clip.dvi().unwrap().text()[4 * width], b'y');
                    input(&mut clip, b"\x1b[2;1H\x1b[30I");
                    assert_eq!(clip.peek_memory(0xf63a) as usize, width);
                } else if mode == 't' {
                    let mut clip = m.clone();
                    input(&mut clip, b"\x1bY#oXy");
                    assert_eq!(clip.dvi().unwrap().text()[4 * width - 1], b'y');
                } else {
                    let mut clip = m.clone();
                    input(&mut clip, &vec![b'X'; width + 1]);
                    assert_eq!(clip.dvi().unwrap().text()[width], b'X');
                }
                if enc == 3 {
                    let mut split = m.clone();
                    input(&mut split, b"\xe2");
                    input(&mut split, b"\x94");
                    input(&mut split, b"\x80");
                    input(&mut split, "é│█🚀".as_bytes());
                    input(&mut split, b"\xe2A");
                    assert_eq!(&split.dvi().unwrap().text()[..7], b"\xf1\xbb\xf5\xef??A");
                    // These used to index beyond the last block glyph into ANSI_INPUT.
                    let mut boundary = m.clone();
                    let codes: String = ('\u{25a0}'..='\u{25bf}').collect();
                    for chunk in codes.as_bytes().chunks(24) {
                        input(&mut boundary, chunk);
                    }
                    assert_eq!(&boundary.dvi().unwrap().text()[..32], &[b'?'; 32]);
                }
                let mut hw = m.clone();
                fk(&mut hw, 6);
                fk(&mut hw, 1);
                fk(&mut hw, 5);
                fk(&mut hw, 5);
                panel_has(&hw, "F5 Flow RTS/CTS");
                press(&mut hw, 6, 7);
                run(&mut hw, 3_000_000);
                assert_eq!(hw.peek_memory(0xf6df), b'H');
                let mut soft = m.clone();
                fk(&mut soft, 6);
                fk(&mut soft, 1);
                fk(&mut soft, 5);
                press(&mut soft, 6, 7);
                run(&mut soft, 3_000_000);
                assert_ne!(soft.peek_memory(0xff42), 0);
                for ext in [false, true] {
                    let mut page = m.dvi().unwrap().text();
                    page[..24 * width].fill(b' ');
                    let mut wire = Vec::new();
                    for row in 0..100 {
                        let mut display = format!("{row:02} ").into_bytes();
                        wire.extend(&display);
                        let (bytes, glyphs): (&[u8], &[u8]) = if !ext {
                            (b"ABCDE", b"ABCDE")
                        } else {
                            match enc {
                                0 => (b"\xda\xc4\xbf\xb3\x82", b"\xf0\xf1\xf2\xf5\xbb"),
                                1 => (b"\x80ASCII", b"ASCII"),
                                2 => (b"\xf0\xf1\xf2\xf5\xbb", b"\xf0\xf1\xf2\xf5\xbb"),
                                _ => ("┌─┐│é".as_bytes(), b"\xf0\xf1\xf2\xf5\xbb"),
                            }
                        };
                        for _ in 0..4 {
                            wire.extend(bytes);
                            display.extend(glyphs);
                        }
                        wire.extend(b"\r\n");
                        if row >= 77 {
                            let at = (row - 77) * width;
                            page[at..at + 23].copy_from_slice(&display);
                        }
                    }
                    page[23 * width] = b'!';
                    wire.push(b'!');
                    let case = format!(
                        "{}-{}-{}",
                        width,
                        name,
                        if ext { "extended" } else { "common" }
                    );
                    for (guest, stat, limit) in [
                        (&m, "88N1D", None),
                        (&hw, "88N1H", Some(16)),
                        (&soft, "88N1E", Some(16)),
                    ] {
                        let a = Audit {
                            m: guest.clone(),
                            baud: 9600,
                            mode,
                        };
                        a.flow_case(stat, &case, &wire, &[], &page, limit);
                    }
                }
            }
        }
    }
}
// Match the power-up profiles, with no visits to Mode, and vary input phase.
fn phases(fixed: &Machine) {
    for mode in ['a', 's', 'v', 't', 'p', 'm'] {
        let pet = matches!(mode, 'p' | 'm');
        for (stat, limit) in [("88N1D", None), ("88N1H", Some(16)), ("88N1E", Some(16))] {
            if pet && stat.ends_with('E') {
                continue;
            }
            let mut root = fixed.clone();
            start_profile(&mut root, if pet { 'p' } else { mode }, stat);
            root.set_serial_line(Some(
                SerialLineSettings::new(9600, 8, SerialParity::None, 1).unwrap(),
            ));
            if pet {
                input(&mut root, if mode == 'm' { b"\x93\x0e" } else { b"\x93" });
            } else {
                input(&mut root, b" \r");
            }
            if (root.peek_memory(0xf63d) == 0) != pet {
                press(&mut root, 6, 5);
                run(&mut root, 1_000_000);
            }
            let w = if pet { 40 } else { 80 };
            let rows = if pet { 25 } else { 24 };
            assert_eq!(root.peek_memory(0xf6df), stat.as_bytes()[4]);
            let mut page = root.dvi().unwrap().text();
            page[..rows * w].fill(b' ');
            let mut wire = vec![];
            for i in 0..100 {
                let mut line = format!("{i:02} ABCDEFGHIJKLMNOPQRST").into_bytes();
                wire.extend(&line);
                wire.extend(if pet { &b"\r"[..] } else { &b"\r\n"[..] });
                if mode == 'm' {
                    line.make_ascii_lowercase();
                }
                if i + rows > 100 {
                    let pos = (i + rows - 101) * w;
                    page[pos..pos + 23].copy_from_slice(&line);
                }
            }
            wire.push(b'!');
            page[(rows - 1) * w] = b'!';
            for i in 0..5 {
                let mut m = root.clone();
                if i > 0 {
                    run(&mut m, i * 1543);
                }
                Audit {
                    m,
                    mode,
                    baud: 9600,
                }
                .flow_case(stat, &format!("phase-{i}"), &wire, &[], &page, limit);
            }
        }
    }
}
fn transitions(fixed: &Machine) {
    let apply = |m: &mut Machine| {
        press(m, 6, 7);
        run(m, 5_000_000);
    };
    for mode in ['a', 's', 'v', 't'] {
        let mut m = fixed.clone();
        connect_stat(&mut m, mode, 9600, false);
        m.set_serial_line(Some(
            SerialLineSettings::new(9600, 8, SerialParity::None, 1).unwrap(),
        ));
        input(&mut m, b"KEEP");
        if m.peek_memory(0xf63d) == 0 {
            press(&mut m, 6, 5);
            run(&mut m, 1_000_000);
        }
        let def = if mode == 'a' { 0 } else { 1 };
        let cycle = |g: &mut Machine| {
            g.set_key(MatrixKey::new(8, 1).unwrap(), true);
            press(g, 8, 3);
            g.release_keys();
            run(g, 500_000);
        };
        let original = m.dvi().unwrap().text();
        for k in [6, 1, 6, 7, 8, 8] {
            fk(&mut m, k);
            if k == 1 {
                cycle(&mut m);
                assert_eq!(m.peek_memory(0xfd34), def);
            }
        }
        assert_eq!(m.peek_memory(0xfd34), def);
        assert_eq!(m.dvi().unwrap().text(), original);
        history_toggle(&mut m);
        key(&mut m, '4');
        run(&mut m, 5_000_000);
        assert_eq!(m.peek_memory(0xfd7d), 44);
        for k in [6, 1, 7] {
            fk(&mut m, k);
        }
        for _ in def..3 {
            fk(&mut m, 6);
        }
        panel_has(&m, "History restarts");
        panel_has(&m, "UTF-8");
        apply(&mut m);
        assert_eq!(m.peek_memory(0xf63c), 40);
        assert_ne!(m.peek_memory(0xf63d), 0);
        assert_eq!(m.peek_memory(0xfd34), 3);
        assert_eq!(m.peek_memory(H_COUNT), 0);
        let mut partial = m.clone();
        input(&mut partial, &[0xe2]);
        cycle(&mut partial);
        assert_eq!(partial.peek_memory(0xfd34), 0);
        input(&mut partial, b"X");
        assert_eq!(partial.dvi().unwrap().text()[0], b'X');
        input(&mut m, "┌─┐".as_bytes());
        assert_eq!(&m.dvi().unwrap().text()[..3], b"\xf0\xf1\xf2");
        if matches!(mode, 'a' | 'v') {
            input(&mut m, "\x1b[4;38H─\x1b[2b!".as_bytes());
            assert_eq!(&m.dvi().unwrap().text()[157..161], b"\xf1\xf1\xf1!");
            input(&mut m, b"\x1b[6;37HABCD\x1b[6;38H\x1b[2P");
            assert_eq!(&m.dvi().unwrap().text()[236..240], b"AD  ");
        }
        let mut live = m.clone();
        history_toggle(&mut m);
        panel_has(&m, "F5 Live");
        cycle(&mut m);
        assert_eq!(m.peek_memory(0xfd34), 3);
        for guest in [&mut m, &mut live] {
            for i in 0..32 {
                let msg = format!("\r\n{i:02} {}", "X".repeat(37));
                input(guest, msg.as_bytes());
            }
        }
        history_toggle(&mut m);
        assert_eq!(word(&m, 0xf639), word(&live, 0xf639));
        assert_eq!(m.dvi().unwrap().text(), live.dvi().unwrap().text());
        // Frozen history updates live rows but intentionally suspends recording.
        assert_eq!(m.peek_memory(H_COUNT), 0);
        assert!(live.peek_memory(H_COUNT) > 0);
        for k in [6, 1, 4, 4] {
            fk(&mut m, k);
        }
        panel_has(&m, "Width 40");
        apply(&mut m);
        panel_has(&m, "PETSCII MIX");
        input(&mut m, b"ABC");
        assert_eq!(&m.dvi().unwrap().text()[..3], b"abc");
        for k in [6, 1, 1] {
            fk(&mut m, k);
        }
        apply(&mut m);
        assert_eq!(m.peek_memory(0xf63c), 40);
        assert_eq!(m.peek_memory(0xfd34), 0);
        input(&mut m, b"\xda\xc4\xbf");
        assert_eq!(&m.dvi().unwrap().text()[..3], b"\xf0\xf1\xf2");
        for k in [6, 1, 7] {
            fk(&mut m, k);
        }
        apply(&mut m);
        assert_eq!(m.peek_memory(0xf63c), 80);
        assert_eq!(m.dvi().unwrap().columns(), 80);
        quit_terminal(&mut m);
        println!(
            "PASS {mode} cancel, 40 columns, UTF-8, history freeze/live, PET MIX, 80 columns, exit"
        );
    }
}

// Serial TX tests driven by the Model 100 keyboard and PASTE path.
fn prepare_out(fixed: &Machine, mode: char, enc: usize, stat: &str) -> Machine {
    let mut m = fixed.clone();
    let pet = matches!(mode, 'p' | 'm');
    start_profile(&mut m, if pet { 'p' } else { mode }, stat);
    m.set_serial_line(Some(
        SerialLineSettings::new(9600, 8, SerialParity::None, 1).unwrap(),
    ));
    if pet {
        input(&mut m, if mode == 'm' { b"\x93\x0e" } else { b"\x93" });
    } else {
        input(&mut m, b" \r");
        let def = if mode == 'a' { 0 } else { 1 };
        if def != enc {
            fk(&mut m, 6);
            fk(&mut m, 1);
            for _ in 0..(enc + 4 - def) % 4 {
                fk(&mut m, 6);
            }
            press(&mut m, 6, 7);
            run(&mut m, 3_000_000);
        }
        assert_eq!(m.peek_memory(0xfd34), enc as u8);
    }
    if (m.peek_memory(0xf63d) == 0) != pet {
        press(&mut m, 6, 5);
        run(&mut m, 1_000_000);
    }
    assert_eq!(m.peek_memory(0xf6df), stat.as_bytes()[4]);
    m
}

fn clip_data(m: &mut Machine, b: &[u8]) {
    let ptr = word(m, 0xf9a5);
    assert_eq!(word(m, 0xfbb0), ptr + 1);
    let mut ram = m.battery_ram().to_vec();
    let i = ptr as usize - 0x8000;
    let n = b.len();
    ram.copy_within(i..(word(m, 0xfbb6) as usize - 0x8000), i + n);
    ram[i..i + n].copy_from_slice(b);
    for addr in [0xfbb0, 0xfbb2, 0xfbb4, 0xfbb6] {
        let j = addr as usize - 0x8000;
        ram[j..j + 2].copy_from_slice(&(word(m, addr) + n as u16).to_le_bytes());
    }
    assert!(m.restore_battery_ram(&ram));
}

fn outbound(fixed: &Machine) {
    // Golden wire bytes from Grouped Full, independent of the assembler.
    // M100, CP437, UTF-8, PET GRPH, PET MIX (hex), then matrix keys (decimal).
    let rows = "80 3f e2988e 3f 3f 66 25
81 3f f09f93ac 3f 3f 66 6
82 3f f09f95bb 3f 3f 66 11
83 3f e28e84 3f 3f 66 1
84 3f f09f9a97 3f 3f 66 2
85 3f f09f9ba8 3f 3f 66 8
86 3f e28c82 3f 3f 66 13
87 3f f09f8683 3f 3f 66 20
88 e3 cf80 7e 3f 66 32
89 fb e2889a 3f 3f 66 19
8a 3f e289a0 3f 3f 66 31
8b e4 e28891 3f 3f 66 9
8c f7 e28988 3f 3f 66 28
8d f1 c2b1 3f 3f 66 43
8e 3f e288ab 3f 3f 66 23
8f 3f e29780 3f 3f 66 18
90 3f e28dbe 3f 3f 66 21
91 ef e288a9 3f 3f 66 22
92 3f e28695 3f 3f 66 27
93 3f f09faf85 3f 3f 66 16
94 3f f09faf88 3f 3f 66 17
95 3f e29982 3f 3f 66 4
96 3f e29980 3f 3f 66 5
97 3f e28485 3f 3f 66 30
98 3f e28691 5e 5e 66 24
99 3f e28693 3f 3f 66 29
9a 3f e28692 3f 3f 66 7
9b 3f e28690 5f 5f 66 15
9c 3f e299a7 3f 3f 66 33
9d 3f e299a2 7a 3f 66 34
9e 3f e299a1 61 3f 66 35
9f 3f e299a4 3f 3f 66 36
a0 3f c2b4 3f 3f 67 28
a1 85 c3a0 3f 3f 67 1
a2 87 c3a7 3f 3f 67 2
a3 9c c2a3 5c 5c 66 39
a4 3f e28098 3f 3f 64 67 28
a5 e6 c2b5 3f 3f 64 67 6
a6 f8 c2b0 3f 3f 64 67 41
a7 3f e296bc 3f 3f 64 67 42
a8 3f e280a0 3f 3f 64 67 43
a9 3f c2a7 3f 3f 67 9
aa 3f c2ae 3f 3f 64 67 19
ab 3f c2a9 3f 3f 64 67 2
ac ac c2bc 3f 3f 67 25
ad 3f c2be 3f 3f 67 27
ae ab c2bd 3f 3f 67 31
af 3f c2b6 3f 3f 67 41
b0 9d c2a5 3f 3f 66 38
b1 8e c384 3f 3f 64 67 8
b2 99 c396 3f 3f 64 67 24
b3 9a c39c 3f 3f 64 67 22
b4 9b c2a2 3f 3f 66 37
b5 3f cb9c 3f 3f 67 26
b6 84 c3a4 3f 3f 67 8
b7 94 c3b6 3f 3f 67 24
b8 81 c3bc 3f 3f 67 22
b9 e1 c39f 3f 3f 64 67 9
ba 3f e284a2 3f 3f 64 67 20
bb 82 c3a9 3f 3f 67 10
bc 97 c3b9 3f 3f 67 29
bd 8a c3a8 3f 3f 67 3
be 3f c2a8 3f 3f 67 43
bf 9f c692 3f 3f 64 67 11
c0 83 c3a2 3f 3f 67 32
c1 88 c3aa 3f 3f 67 34
c2 8c c3ae 3f 3f 67 39
c3 93 c3b4 3f 3f 67 40
c4 96 c3bb 3f 3f 67 38
c5 3f cb86 3f 3f 67 42
c6 89 c3ab 3f 3f 67 18
c7 8b c3af 3f 3f 67 23
c8 a0 c3a1 3f 3f 67 16
c9 a1 c3ad 3f 3f 67 15
ca a2 c3b3 3f 3f 67 7
cb a3 c3ba 3f 3f 67 14
cc ad c2a1 3f 3f 67 21
cd a4 c3b1 3f 3f 67 5
ce 3f c3a3 3f 3f 67 0
cf 3f c3b5 3f 3f 67 30
d0 92 c386 3f 3f 64 67 32
d1 91 c3a6 3f 3f 64 67 34
d2 8f c385 3f 3f 64 67 39
d3 86 c3a5 3f 3f 64 67 40
d4 3f c398 3f 3f 64 67 38
d5 3f c3b8 3f 3f 64 67 23
d6 a5 c391 3f 3f 64 67 18
d7 90 c389 3f 3f 64 67 10
d8 3f c381 3f 3f 64 67 16
d9 3f c38d 3f 3f 64 67 15
da 3f c393 3f 3f 64 67 7
db 3f c39a 3f 3f 64 67 14
dc a8 c2bf 3f 3f 64 67 21
dd 3f c399 3f 3f 64 67 29
de 3f c388 3f 3f 64 67 3
df 3f c380 3f 3f 64 67 1
e0 ff c2a0 a0 a0 64 66 0
e1 3f e29698 be be 64 66 32
e2 3f e2969d bc bc 64 66 33
e3 3f e29696 bb bb 64 66 34
e4 3f e29697 ac ac 64 66 35
e5 3f e2969a bf bf 64 66 36
e6 3f e2969e 3f 3f 64 66 37
e7 df e29680 3f 3f 64 66 16
e8 dc e29684 a2 a2 64 66 17
e9 dd e2968c a1 a1 64 66 18
ea de e29690 3f 3f 64 66 19
eb 3f e2969b 3f 3f 64 66 8
ec 3f e2969c 3f 3f 64 66 9
ed 3f e29699 3f 3f 64 66 10
ee 3f e2969f 3f 3f 64 66 11
ef db e29688 3f 3f 64 66 1
f0 da e2948c b0 b0 64 66 22
f1 c4 e29480 60 60 64 66 25
f2 bf e29490 ae ae 64 66 24
f3 c2 e294ac b2 b2 64 66 23
f4 c3 e2949c ab ab 64 66 14
f5 b3 e29482 7d 7d 64 66 27
f6 c0 e29494 ad ad 64 66 6
f7 d9 e29498 bd bd 64 66 30
f8 c1 e294b4 b1 b1 64 66 29
f9 b4 e294a4 b3 b3 64 66 7
fa c5 e294bc 7b 7b 64 66 15
fb 3f e297a4 a9 a9 64 66 13
fc 3f e297a2 3f 3f 64 66 20
fd 3f e297a5 3f 3f 64 66 12
fe 3f e297a3 3f 3f 64 66 21
ff b1 e29692 a6 a6 64 66 2";
    for (mode, enc) in [('a', 0), ('s', 1), ('t', 2), ('v', 3), ('p', 4), ('m', 5)] {
        let m = prepare_out(fixed, mode, enc, "88N1D");
        let mut buf = [0u8; 1024];
        let mut sample = m.clone();
        clip_data(&mut sample, b"xyz\xf1\xbb\x81");
        press(&mut sample, 6, 4);
        run(&mut sample, 4_000_000);
        let n = sample.read_serial(&mut buf);
        let expected: &[u8] = match enc {
            0 => b"xyz\xc4\x82?",
            1 | 2 => b"xyz\xf1\xbb\x81",
            3 => "xyz─é📬".as_bytes(),
            4 | 5 => b"XYZ\x60??",
            _ => unreachable!(),
        };
        assert_eq!(&buf[..n], expected, "paste {mode}");
        eprintln!("PASTE {mode} {:02x?}", &buf[..n]);
        for row in rows.lines() {
            let mut g = m.clone();
            let mut it = row.split_whitespace();
            let code = it.next().unwrap();
            let outputs = [
                it.next().unwrap(),
                code,
                code,
                it.next().unwrap(),
                it.next().unwrap(),
                it.next().unwrap(),
            ];
            for k in it {
                let p = k.parse::<u8>().unwrap();
                g.set_key(MatrixKey::new(p / 8, p % 8).unwrap(), true);
            }
            run(&mut g, 160000);
            g.release_keys();
            run(&mut g, 320000);
            let n = g.read_serial(&mut buf);
            let actual = buf[..n]
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect::<String>();
            assert_eq!(actual, outputs[enc as usize], "key {mode} {code}");
            println!("KEY {mode} {code} {actual}");
        }
    }
}

fn duplex(fixed: &Machine) {
    let raw = std::env::var_os("RAW_BASE").is_some();
    for (mode, enc) in [
        ('a', 0),
        ('v', 0),
        ('a', 3),
        ('s', 3),
        ('v', 3),
        ('t', 3),
        ('p', 4),
        ('m', 5),
    ] {
        let pet = matches!(mode, 'p' | 'm');
        for (stat, limit) in [("88N1H", Some(16)), ("88N1E", Some(16)), ("88N1D", None)] {
            if pet && stat.ends_with('E') {
                continue;
            }
            let root = prepare_out(fixed, mode, enc, stat);
            let w = if pet { 40 } else { 80 };
            let rows = if pet { 25 } else { 24 };
            let mut page = root.dvi().unwrap().text();
            page[..rows * w].fill(b' ');
            let mut wire = vec![];
            for i in 0..100 {
                let mut line = format!("{i:02} ABCDEFGHIJKLMNOPQRST").into_bytes();
                wire.extend(&line);
                wire.extend(if pet { &b"\r"[..] } else { &b"\r\n"[..] });
                if mode == 'm' {
                    line.make_ascii_lowercase();
                }
                if i + rows > 100 {
                    let at = (i + rows - 101) * w;
                    page[at..at + 23].copy_from_slice(&line);
                }
            }
            wire.push(b'!');
            page[(rows - 1) * w] = b'!';
            for kind in ["ascii", "graphics", "key"] {
                let mut m = root.clone();
                let (unit, out): (&[u8], &[u8]) = match (kind, enc) {
                    ("ascii", _) => (b"012345", b"012345"),
                    ("key", _) => (
                        b"\xf1",
                        match enc {
                            0 => b"\xc4",
                            3 => b"\xe2\x94\x80",
                            _ => b"\x60",
                        },
                    ),
                    (_, 0) => (b"\xf0\xf1\xf2\xf5\xbb\xcd", b"\xda\xc4\xbf\xb3\x82\xa4"),
                    (_, 3) => (b"\xf0\xf1\xf2\xf5\xbb\xcd", "┌─┐│éñ".as_bytes()),
                    _ => (b"\xf0\xf1\xf2\xf5\xf6\xf7", b"\xb0\x60\xae\x7d\xad\xbd"),
                };
                let repeat = if kind == "key" { 1 } else { 16 };
                let expected = if raw { unit } else { out }.repeat(repeat);
                if kind != "key" {
                    clip_data(&mut m, &unit.repeat(repeat));
                }
                if kind == "key" && raw && matches!(mode, 'v' | 't' | 'p' | 'm') {
                    continue;
                }
                Audit {
                    m,
                    mode,
                    baud: 9600,
                }
                .flow_case(
                    stat,
                    &format!("phase-{kind}-{enc}"),
                    &wire,
                    &expected,
                    &page,
                    limit,
                );
            }
        }
    }
}

fn tx_run(fixed: &Machine) {
    let raw = std::env::var_os("RAW_BASE").is_some();
    println!("TX mode encoding payload chars wire_bytes bytes_per_sec glyphs_per_sec");
    for (mode, enc) in [('a', 0), ('v', 3), ('p', 4), ('m', 5)] {
        let root = prepare_out(fixed, mode, enc, "88N1H");
        for kind in [
            "ascii", "graphics", "latin", "accents", "symbols", "all_cp", "fallback",
        ] {
            if enc != 0 && !matches!(kind, "ascii" | "graphics" | "latin") {
                continue;
            }
            if enc >= 4 && kind == "latin" {
                continue;
            }
            let mut m = root.clone();
            let (s, encoded): (&[u8], &[u8]) = match (kind, enc) {
                ("ascii", _) => (b"012345", b"012345"),
                ("accents", 0) => (b"\xa1\xa2\xa3\xa5\xa6\xac\xae\xb0\xb1\xb2\xb3\xb4\xb6\xb7\xb8\xb9\xbb\xbc\xbd\xbf\xc0\xc1\xc2\xc3\xc4\xc6\xc7\xc8\xc9\xca\xcb\xcc\xcd\xd0\xd1\xd2\xd3\xd6\xd7\xdc", b"\x85\x87\x9c\xe6\xf8\xac\xab\x9d\x8e\x99\x9a\x9b\x84\x94\x81\xe1\x82\x97\x8a\x9f\x83\x88\x8c\x93\x96\x89\x8b\xa0\xa1\xa2\xa3\xad\xa4\x92\x91\x8f\x86\xa5\x90\xa8"),
                ("symbols", 0) => (b"\x88\x89\x8b\x8c\x8d\x91", b"\xe3\xfb\xe4\xf7\xf1\xef"),
                ("all_cp", 0) => (b"\x88\x89\x8b\x8c\x8d\x91\xa1\xa2\xa3\xa5\xa6\xac\xae\xb0\xb1\xb2\xb3\xb4\xb6\xb7\xb8\xb9\xbb\xbc\xbd\xbf\xc0\xc1\xc2\xc3\xc4\xc6\xc7\xc8\xc9\xca\xcb\xcc\xcd\xd0\xd1\xd2\xd3\xd6\xd7\xdc\xe0\xe7\xe8\xe9\xea\xef\xf0\xf1\xf2\xf3\xf4\xf5\xf6\xf7\xf8\xf9\xfa\xff", b"\xe3\xfb\xe4\xf7\xf1\xef\x85\x87\x9c\xe6\xf8\xac\xab\x9d\x8e\x99\x9a\x9b\x84\x94\x81\xe1\x82\x97\x8a\x9f\x83\x88\x8c\x93\x96\x89\x8b\xa0\xa1\xa2\xa3\xad\xa4\x92\x91\x8f\x86\xa5\x90\xa8\xff\xdf\xdc\xdd\xde\xdb\xda\xc4\xbf\xc2\xc3\xb3\xc0\xd9\xc1\xb4\xc5\xb1"),
                ("fallback", 0) => (b"\x80\x81\x82\x83\x84\x85\x86\x87\x8a\x8e\x8f\x90\x92\x93\x94\x95\x96\x97\x98\x99\x9a\x9b\x9c\x9d\x9e\x9f\xa0\xa4\xa7\xa8\xa9\xaa\xab\xad\xaf\xb5\xba\xbe\xc5\xce\xcf\xd4\xd5\xd8\xd9\xda\xdb\xdd\xde\xdf\xe1\xe2\xe3\xe4\xe5\xe6\xeb\xec\xed\xee\xfb\xfc\xfd\xfe", b"\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f\x3f"),
                ("latin", 0) => (b"\xcd", b"\xa4"),
                ("latin", 3) => (b"\xcd", "ñ".as_bytes()),
                (_, 0) => (b"\xf0\xf1\xf2\xf5\xbb\xcd", b"\xda\xc4\xbf\xb3\x82\xa4"),
                (_, 3) => (b"\xf0\xf1\xf2\xf5\xbb\xcd", "┌─┐│éñ".as_bytes()),
                _ => (b"\xf0\xf1\xf2\xf5\xf6\xf7", b"\xb0\x60\xae\x7d\xad\xbd"),
            };
            let data = s.repeat(96 / s.len());
            let expected = if raw { s } else { encoded }.repeat(96 / s.len());
            clip_data(&mut m, &data);
            let mut out = Vec::<u8>::new();
            let mut buf = [0; 32];
            let start = m.cycles();
            let (mut first, mut last) = (0, 0);
            let key = MatrixKey::new(6, 4).unwrap();
            m.set_key(key, true);
            while m.cycles() - start < CPU_CLOCK_HZ as u128 * 2 {
                run(&mut m, 128);
                if m.cycles() - start > 150000 {
                    m.set_key(key, false);
                }
                let n = m.read_serial(&mut buf);
                if n > 0 {
                    if out.is_empty() {
                        first = m.cycles();
                    }
                    last = m.cycles();
                    out.extend(&buf[..n]);
                }
                if out.len() >= expected.len() && m.cycles() - last > 300000 {
                    break;
                }
            }
            assert_eq!(out, expected);
            let rate = (out.len() - 1) as f64 * CPU_CLOCK_HZ as f64 / (last - first) as f64;
            println!(
                "TX {mode} {enc} {kind} {} {} {rate:.2} {:.2}",
                data.len(),
                out.len(),
                rate * data.len() as f64 / out.len() as f64
            );
        }
    }
}
