// Standalone compatibility probes. Clone the guest after setup so that a
// missing terminator, cursor mode or attribute cannot affect the next case.
use super::*;
use model100_core::{SerialLineSettings, SerialParity};
#[cfg(feature = "flow")]
mod flow;
#[cfg(feature = "hayes")]
mod hayes;
mod nano;
#[cfg(feature = "hayes")]
mod retro;
// Both audits use the same line settings. The sender never adds idle frames.
const SERIAL_CASES: [(u32, bool); 5] = [
    (2400, false),
    (4800, false),
    (4800, true),
    (9600, false),
    (9600, true),
];

fn hardware(m: &mut Machine) {
    fk(m, 6);
    fk(m, 1);
    fk(m, 5);
    panel_has(m, "F5 Flow RTS/CTS");
    press(m, 6, 7);
    run(m, 3_000_000);
    panel_has(m, "8N1H");
    assert_eq!(m.peek_memory(0xff42), 0);
    assert!(!m.rts_paused());
}

pub(super) fn start(mut fixed: Machine, firmware: &Path) {
    if !cfg!(feature = "hayes") && Path::new("nano").is_dir() {
        nano::start(fixed, firmware);
        return;
    }
    boot_dvi(&mut fixed, firmware);
    check_disk(&fixed);
    press(&mut fixed, 6, 7);
    command(&mut fixed, "CALL63012");
    if cfg!(feature = "hayes") {
        #[cfg(feature = "hayes")]
        if Path::new("retro.live").exists() || Path::new("pet-retrocampus-23-replay-0.bin").exists()
        {
            retro::start(fixed);
        } else {
            hayes::start(fixed);
        }
        return;
    }
    if cfg!(feature = "flow") {
        #[cfg(feature = "flow")]
        flow::start(fixed);
        return;
    }
    println!(
        "baud\tmode\tcase\tbytes\treads\toverruns\tfull_returns\twrong_cells\tfirst_difference_or_pixels\texpected_reply\tactual_reply\tcheck"
    );
    for mode in ['a', 'v'] {
        for baud in [2400, 4800, 9600] {
            let mut m = fixed.clone();
            connect_stat(&mut m, mode, baud, false);
            m.set_serial_line(Some(
                SerialLineSettings::new(baud, 8, SerialParity::None, 1).unwrap(),
            ));
            input(&mut m, b"\x1bc");
            expect_output(&mut m, b"");
            let a = Audit { m, baud, mode };
            a.probes();
        }
    }
}
struct Audit {
    m: Machine,
    baud: u32,
    mode: char,
}
fn escaped(b: &[u8]) -> String {
    b.escape_ascii().to_string()
}
fn feed(m: &mut Machine, data: &[u8]) -> Vec<u8> {
    feed_chunk(m, data, 2_500_000)
}
fn feed_chunk(m: &mut Machine, mut data: &[u8], drain: u64) -> Vec<u8> {
    let mut answer = vec![];
    let mut buf = [0; 1024];
    // Even at 9600, far fewer than 1024 bytes arrive per 40k cycles.
    for _ in 0..5000 {
        let n = m.receive_serial(data);
        data = &data[n..];
        run(m, 40_000);
        let n = m.read_serial(&mut buf);
        answer.extend_from_slice(&buf[..n]);
        if data.is_empty() && !m.serial_input_pending() {
            run(m, drain);
            let n = m.read_serial(&mut buf);
            answer.extend_from_slice(&buf[..n]);
            return answer;
        }
    }
    panic!("serial queue stalled")
}
fn put(page: &mut [u8], r: usize, c: usize, s: &[u8]) {
    let i = (r - 1) * 80 + c - 1;
    page[i..i + s.len()].copy_from_slice(s);
}
impl Audit {
    fn probe(&self, id: &str, data: &[u8], r: usize, c: usize, cells: &[(usize, usize, &[u8])]) {
        let mut page = self.m.dvi().unwrap().text();
        for &(y, x, s) in cells {
            put(&mut page, y, x, s);
        }
        self.check(id, data, r, c, &page, b"");
    }
    fn check(&self, id: &str, data: &[u8], r: usize, c: usize, page: &[u8], prefix: &[u8]) {
        let mut wire = data.to_vec();
        wire.extend_from_slice(b"\x1b[6n");
        let mut expected = prefix.to_vec();
        expected.extend_from_slice(format!("\x1b[{r};{c}R").as_bytes());
        let mut m = self.m.clone();
        let (reads, lost, full) = m.audit_counts();
        let answer = if id.ends_with("-paced") {
            // Same bytes on the same line, with a drain interval between chunks.
            wire.chunks(32)
                .flat_map(|chunk| feed_chunk(&mut m, chunk, 250_000))
                .collect()
        } else {
            feed(&mut m, &wire)
        };
        assert_eq!(m.peek_memory(0xff86), 0, "undrained ROM queue for {id}");
        let (nr, nl, nf) = m.audit_counts();
        let text = m.dvi().unwrap().text();
        assert_eq!(page.len(), text.len());
        let mut errors = 0;
        let mut first = String::from("-");
        for (i, (e, a)) in page.iter().zip(text.iter()).enumerate() {
            if e != a {
                if errors == 0 {
                    first = format!("{},{} {:02x}>{:02x}", i / 80 + 1, i % 80 + 1, e, a);
                }
                errors += 1;
            }
        }
        let ok = errors == 0
            && answer == expected
            && nr - reads == wire.len() as u64
            && nl == lost
            && nf == full;
        println!(
            "{}\t{}\t{id}\t{}\t{}\t{}\t{}\t{errors}\t{first}\t{}\t{}\t{}",
            self.baud,
            self.mode,
            wire.len(),
            nr - reads,
            nl - lost,
            nf - full,
            escaped(&expected),
            escaped(&answer),
            if ok { "PASS" } else { "DIFF" }
        );
    }
    fn probes(&self) {
        let vt = self.mode == 'v';
        let p = |id, data: &[u8], r, c, cells: &[(usize, usize, &[u8])]| {
            self.probe(id, data, r, c, cells)
        };
        let page = self.m.dvi().unwrap().text();
        self.check("DSR", b"\x1b[5n", 1, 1, &page, b"\x1b[0n");
        p("CUP", b"\x1b[3;4H!", 3, 5, &[(3, 4, b"!")]);
        p("HVP", b"\x1b[4;7f!", 4, 8, &[(4, 7, b"!")]);
        p(
            "defaults",
            b"\x1b[3;4H\x1b[H!\x1b[;5H?\x1b[0;0H",
            1,
            1,
            &[(1, 1, b"!   ?")],
        );
        p(
            "relative",
            b"\x1b[7;8H\x1b[4A1\x1b[3B2\x1b[5C3\x1b[6D4",
            6,
            11,
            &[(3, 8, b"1"), (6, 9, b"24    3")],
        );
        p("zero", b"\x1b[B\x1b[0C", 2, 2, &[]);
        p("bounds", b"\x1b[999;999H\x1b[999A\x1b[999D", 1, 1, &[]);
        p("CHA-VPA", b"\x1b[11G\x1b[4d!", 4, 12, &[(4, 11, b"!")]);
        p(
            "CR-LF-BS",
            b"AB\x08C\nD\rE",
            2,
            2,
            &[(1, 1, b"AC"), (2, 1, b"E D")],
        );
        p(
            "HT-preserve",
            b"ABCDEFGHIJK\r\tX",
            1,
            10,
            &[(1, 1, b"ABCDEFGHXJK")],
        );
        p(
            "HT-custom",
            b"\x1b[3g\x1b[6G\x1bH\r\tX",
            1,
            7,
            &[(1, 6, b"X")],
        );
        p("HT", b"X\tY", 1, 10, &[(1, 1, b"X"), (1, 9, b"Y")]);
        p(
            "IND-NEL",
            b"\x1b[3;5H\x1bDX\x1bEY",
            5,
            2,
            &[(4, 5, b"X"), (5, 1, b"Y")],
        );
        p("RI", b"\x1b[5;2H\x1bM!", 4, 3, &[(4, 2, b"!")]);
        p(
            "RI-top",
            b"A\x1b[H\x1bM!",
            1,
            2,
            &[(1, 1, b"!"), (2, 1, b"A")],
        );
        p(
            "split-paced",
            b"\x1b[1;1Habcdefghijklmnopqrstuvw\x1b[12;10HX",
            12,
            11,
            &[(1, 1, b"abcdefghijklmnopqrstuvw"), (12, 10, b"X")],
        );
        p(
            "ESC78",
            b"\x1b[3;6H\x1b7\x1b[H\x1b8!",
            3,
            7,
            &[(3, 6, b"!")],
        );
        p("EL0", b"ABCDE\x1b[3G\x1b[K", 1, 3, &[(1, 1, b"AB")]);
        p("EL1", b"ABCDE\x1b[3G\x1b[1K", 1, 3, &[(1, 4, b"DE")]);
        p("EL2", b"ABCDE\x1b[3G\x1b[2K", 1, 3, &[]);
        p(
            "ED0",
            b"1\r\nABC\r\n3\x1b[2;2H\x1b[J",
            2,
            2,
            &[(1, 1, b"1"), (2, 1, b"A")],
        );
        p(
            "ED1",
            b"1\r\nABC\r\n3\x1b[2;2H\x1b[1J",
            2,
            2,
            &[(2, 3, b"C"), (3, 1, b"3")],
        );
        p("ED2", b"A\x1b[4;9HB\x1b[2J", 4, 10, &[]);
        p(
            "cancel",
            b"A\x1b[4\x18B\x1b[5\x1aC",
            1,
            4,
            &[(1, 1, b"ABC")],
        );
        p(
            "unknown",
            b"A\x1b[12~B\x1b[3:2mC\x1b[1;2;3;4;5;6;7;8;9HD",
            1,
            5,
            &[(1, 1, b"ABCD")],
        );
        p("wrap", b"\x1b[2;80HXY", 3, 2, &[(2, 80, b"XY")]);
        p("RIS", b"ABC\x1bc!", 1, 2, &[(1, 1, b"!")]);
        if vt {
            self.check("DA", b"\x1b[c", 1, 1, &page, b"\x1b[?1;0c");
            p(
                "region",
                b"A\x1b[2;4r\x1b[3;1HB\x1b[4;1HC\n",
                4,
                2,
                &[(1, 1, b"A"), (2, 1, b"B"), (3, 1, b"C")],
            );
            p(
                "origin",
                b"\x1b[4;10r\x1b[?6h\x1b[2;3H!",
                2,
                4,
                &[(5, 3, b"!")],
            );
            p("LNM", b"\x1b[20hA\nB", 2, 2, &[(1, 1, b"A"), (2, 1, b"B")]);
        }
        p("no-wrap", b"\x1b[?7l\x1b[1;80HXY", 1, 80, &[(1, 80, b"Y")]);
        p(
            "delayed",
            b"\x1b[1;80HX\rY",
            1,
            2,
            &[(1, 80, b"X"), (1, 1, b"Y")],
        );
        p(
            "edge-CRLF",
            b"\x1b[1;80HX\r\nY",
            2,
            2,
            &[(1, 80, b"X"), (2, 1, b"Y")],
        );
        p(
            "edge-SGR",
            b"\x1b[1;80HX\x1b[31mY",
            2,
            2,
            &[(1, 80, b"X"), (2, 1, b"Y")],
        );
        p(
            "edge-CUP",
            b"\x1b[1;80HX\x1b[4;2HY",
            4,
            3,
            &[(1, 80, b"X"), (4, 2, b"Y")],
        );
        p(
            "wrap-on",
            b"\x1b[?25;7l\x1b[1;80HAB\x1b[?7;25hCD",
            2,
            2,
            &[(1, 80, b"C"), (2, 1, b"D")],
        );
        p("CNL-CPL", b"\x1b[4;6H\x1b[2EX\x1b[F", 5, 1, &[(6, 1, b"X")]);
        p(
            "CSI-su",
            b"\x1b[4;9H\x1b[s\x1b[H\x1b[u!",
            4,
            10,
            &[(4, 9, b"!")],
        );
        p(
            "IL",
            b"A\r\nB\r\nC\x1b[2;1H\x1b[2L",
            2,
            1,
            &[(1, 1, b"A"), (4, 1, b"B"), (5, 1, b"C")],
        );
        p(
            "DL",
            b"A\r\nB\r\nC\r\nD\x1b[2;1H\x1b[2M",
            2,
            1,
            &[(1, 1, b"A"), (2, 1, b"D")],
        );
        p("ICH", b"ABCD\x1b[2G\x1b[2@", 1, 2, &[(1, 1, b"A  BCD")]);
        p("DCH", b"ABCD\x1b[2G\x1b[2P", 1, 2, &[(1, 1, b"AD")]);
        p("ECH", b"ABCD\x1b[2G\x1b[2X", 1, 2, &[(1, 1, b"A  D")]);
        p("SU", b"A\r\nB\x1b[S", 2, 2, &[(1, 1, b"B")]);
        p("SD", b"A\r\nB\x1b[T", 2, 2, &[(2, 1, b"A"), (3, 1, b"B")]);
        p("REP", b"X\x1b[3b", 1, 5, &[(1, 1, b"XXXX")]);
        p("CHT", b"\x1b[2I", 1, 17, &[]);
        p("CBT", b"\x1b[18G\x1b[2Z", 1, 9, &[]);
        p(
            "strings",
            b"A\x1b]0;name\x07B\x1bPx\x1b\\C\x1b_abc\x1b\\D",
            1,
            5,
            &[(1, 1, b"ABCD")],
        );
        p("string-CAN", b"A\x1b]x\x18B", 1, 3, &[(1, 1, b"AB")]);
        p(
            "CSI-CR",
            b"ABC\x1b[2\rBX",
            3,
            2,
            &[(1, 1, b"ABC"), (3, 1, b"X")],
        );

        p(
            "CSI-abort",
            b"A\x1b[5;\x1b[2;2HB",
            2,
            3,
            &[(1, 1, b"A"), (2, 2, b"B")],
        );
        p(
            "string-ESC",
            b"A\x1b]ignored\x1b[2;2HB",
            2,
            3,
            &[(1, 1, b"A"), (2, 2, b"B")],
        );
        p("invalid-designator", b"A\x1b(\x18B", 1, 3, &[(1, 1, b"AB")]);
        p(
            "custom-tabs",
            b"\x1b[3g\x1b[6G\x1bH\x1b[11G\x1bH\r\x1b[2IX\x1b[2ZY",
            1,
            7,
            &[(1, 6, b"Y"), (1, 11, b"X")],
        );
        p("tab-clip", b"\x1b[999I\x1b[999Z", 1, 1, &[]);
        p("REP-wrap", b"\x1b[1;79H#\x1b[3b", 2, 3, &[(1, 79, b"####")]);
        p("REP-reset", b"Z\x1bc\x1b[b", 1, 1, &[]);
        p("DCH-clip", b"abc\x1b[2G\x1b[999P", 1, 2, &[(1, 1, b"a")]);
        p(
            "ICH-tail",
            b"\x1b[3;75HABCDE\x1b[76G\x1b[2@",
            3,
            76,
            &[(3, 75, b"A  BCD")],
        );
        p(
            "ECH-tail",
            b"\x1b[3;75HABCDE\x1b[76G\x1b[999X",
            3,
            76,
            &[(3, 75, b"A")],
        );
        p("SU-count", b"A\r\nB\r\nC\x1b[2S", 3, 2, &[(1, 1, b"C")]);
        p(
            "SD-count",
            b"A\r\nB\r\nC\x1b[2T",
            3,
            2,
            &[(3, 1, b"A"), (4, 1, b"B"), (5, 1, b"C")],
        );
        if vt {
            p(
                "DEC-SU",
                b"A\r\nB\r\nC\r\nD\r\nE\x1b[2;4r\x1b[2S",
                1,
                1,
                &[(1, 1, b"A"), (2, 1, b"D"), (5, 1, b"E")],
            );
            p(
                "DEC-SD",
                b"A\r\nB\r\nC\r\nD\r\nE\x1b[2;4r\x1b[2T",
                1,
                1,
                &[(1, 1, b"A"), (4, 1, b"B"), (5, 1, b"E")],
            );
            p(
                "DEC-IL",
                b"A\r\nB\r\nC\r\nD\r\nE\x1b[2;4r\x1b[3;2H\x1b[L",
                3,
                2,
                &[(1, 1, b"A"), (2, 1, b"B"), (4, 1, b"C"), (5, 1, b"E")],
            );
            p(
                "DEC-DL",
                b"A\r\nB\r\nC\r\nD\r\nE\x1b[2;4r\x1b[3;2H\x1b[M",
                3,
                2,
                &[(1, 1, b"A"), (2, 1, b"B"), (3, 1, b"D"), (5, 1, b"E")],
            );
            p("DEC-REP", b"\x1b(0q\x1b[3b", 1, 5, &[(1, 1, b"----")]);
        } else {
            p(
                "CP437-REP",
                b"\xc4\x1b[3b",
                1,
                5,
                &[(1, 1, b"\xf1\xf1\xf1\xf1")],
            );
            p("C1-CSI", b"\x9b3;4H!", 3, 5, &[(3, 4, b"!")]);
            p(
                "CP437",
                b"\xda\xc4\xbf\r\n\xb3\xdb\xb3\r\n\xc0\xc4\xd9\r\n\xc9\xcd\xbb\xb0\xb1\xb2",
                4,
                7,
                &[
                    (1, 1, b"\xf0\xf1\xf2"),
                    (2, 1, b"\xf5\xef\xf5"),
                    (3, 1, b"\xf6\xf1\xf7"),
                    (4, 1, b"\xf0\xf1\xf2\x8c\xff\x8c"),
                ],
            );
        }
        if !vt {
            let band = b"T\x1b[3;1HB\x1b[4;1HC\x1b[5;1HF\x1b[2;4r";
            for (name, op, r, c, cells) in [
                (
                    "index",
                    &b"\x1b[4;1H\x1bD"[..],
                    4,
                    1,
                    &[(2, 1, &b"B"[..]), (3, 1, b"C")][..],
                ),
                ("lf", b"\x1b[4;1H\n", 4, 1, &[(2, 1, b"B"), (3, 1, b"C")]),
                ("reverse", b"\x1b[2;1H\x1bM", 2, 1, &[(4, 1, b"B")]),
                (
                    "wrap",
                    b"\x1b[4;80HXY",
                    4,
                    2,
                    &[(2, 1, b"B"), (3, 1, b"C"), (3, 80, b"X"), (4, 1, b"Y")],
                ),
                ("pan-up", b"\x1b[2S", 1, 1, &[(2, 1, b"C")]),
                ("pan-down", b"\x1b[T", 1, 1, &[(4, 1, b"B")]),
                ("delete", b"\x1b[3;1H\x1b[M", 3, 1, &[(3, 1, b"C")]),
                ("insert", b"\x1b[3;1H\x1b[L", 3, 1, &[(4, 1, b"B")]),
                (
                    "outside",
                    b"\x1b[5;1H\x1b[M",
                    5,
                    1,
                    &[(3, 1, b"B"), (4, 1, b"C")],
                ),
                (
                    "invalid",
                    b"\x1b[4;1H\x1b[4;4r\x1b[3;2r\x1b[2;3;4r\n",
                    4,
                    1,
                    &[(2, 1, b"B"), (3, 1, b"C")],
                ),
                (
                    "reset",
                    b"\x1b[r\x1b[4;1H\n",
                    5,
                    1,
                    &[(3, 1, b"B"), (4, 1, b"C")],
                ),
            ] {
                let mut expected = vec![(1, 1, &b"T"[..]), (5, 1, b"F")];
                expected.extend_from_slice(cells);
                self.probe(
                    &format!("region-{name}"),
                    &[band, op].concat(),
                    r,
                    c,
                    &expected,
                );
            }
        }
        for visible in [false, true] {
            let mut edge = Audit {
                m: self.m.clone(),
                baud: self.baud,
                mode: self.mode,
            };
            if (edge.m.peek_memory(0xf63d) != 0) != visible {
                press(&mut edge.m, 6, 5);
                run(&mut edge.m, 1_000_000);
            }
            let last = if visible || vt { 24 } else { 25 };
            let label = if visible { "on" } else { "off" };
            assert_eq!(edge.m.peek_memory(0xf63d) != 0, visible);
            if !vt {
                edge.probe(
                    &format!("region-last-{label}"),
                    format!("T\x1b[3;1HR\x1b[2;{last}r\x1b[{last};1H\nZ").as_bytes(),
                    last,
                    2,
                    &[(1, 1, b"T"), (2, 1, b"R"), (last, 1, b"Z")],
                );
                edge.probe(
                    &format!("region-below-{label}"),
                    format!("T\x1b[2;4r\x1b[{last};1HX\nZ").as_bytes(),
                    last,
                    3,
                    &[(1, 1, b"T"), (last, 1, b"XZ")],
                );
            }
            let seq = "T\x1b[2;1HR\x1b[999;999HX";
            edge.probe(
                &format!("edit-{label}"),
                format!("T\x1b[{last};78HAB\x1b[78G\x1b[@").as_bytes(),
                last,
                78,
                &[(1, 1, b"T"), (last, 79, b"AB")],
            );
            let cells = [(1, 1, &b"T"[..]), (2, 1, b"R"), (last, 80, b"X")];
            edge.probe(&format!("edge-{label}"), seq.as_bytes(), last, 80, &cells);
            edge.probe(
                &format!("scroll-{label}"),
                format!("{seq}Y").as_bytes(),
                last,
                2,
                &[(1, 1, b"R"), (last - 1, 80, b"X"), (last, 1, b"Y")],
            );
        }
        self.styles();
        self.loads(|id, data, r, c, page, reply| self.check(id, data, r, c, page, reply));
    }
    // Compare identical glyphs over several blink phases. A changed glyph is
    // only a visual distinction, not necessarily a faithful rendition.
    fn styles(&self) {
        for (id, style, distinct) in [
            ("bold", "1", true),
            ("underline", "4", true),
            ("blink", "5", true),
            ("inverse", "7", true),
            ("reset", "7;0", false),
            ("positive", "7;27", false),
            ("fg", "31", true),
            ("bg", "44", true),
            ("combined", "1;31;47;7", true),
            ("fg-reset", "31;39", false),
            ("bg-reset", "44;49", false),
            ("bright", "97;104", true),
            ("bold-red", "1;31", false),
            ("bold-off", "1;31;22", true),
            ("rgb-both", "38;2;0;7;27;48;2;0;7;27", false),
            ("rgb-trailing", "38;2;0;7;27;48;2;0;7;27;7", true),
            ("rgb-preserve", "7;48;2;27;0;27", true),
            ("indexed-trailing", "48;5;0;7", true),
            ("colon", "38:2::7:0:27;7", true),
            ("indexed-red", "38;5;196", true),
            ("indexed-bg", "48;5;21", true),
            ("indexed-black-bg", "48;5;16", false),
            ("rgb-bg", "48;2;0;64;255", true),
            ("rgb-fg", "38;2;255;0;0", true),
            ("rgb-colon", "48:2::0:0:200", true),
            ("index-colon", "48:5:4", true),
            ("color-cancel", "44;49;38;5;7", false),
            ("index-seven-bg-black", "38;5;7;48;5;0", false),
            ("indexed7", "38;5;7", false),
            ("rgb7", "38;2;7;40;50", false),
        ] {
            let mut m = self.m.clone();
            let (reads, lost, full) = m.audit_counts();
            let data = format!("R\x1b[{style}mR\x1b[0mR\x1b[6n");
            let answer = feed(&mut m, data.as_bytes());
            let (nr, nl, nf) = m.audit_counts();
            let mut phases = vec![];
            let mut reset = true;
            for _ in 0..6 {
                let pixels = m.dvi().unwrap().framebuffer();
                let mut changed = 0;
                for y in 0..8 {
                    for x in 0..8 {
                        let i = y * 640 + x;
                        changed += usize::from(pixels[i] != pixels[i + 8]);
                        reset &= pixels[i] == pixels[i + 16];
                    }
                }
                phases.push(changed);
                run(&mut m, 500_000);
            }
            let mut page = self.m.dvi().unwrap().text();
            put(&mut page, 1, 1, b"RRR");
            let errors = m
                .dvi()
                .unwrap()
                .text()
                .iter()
                .zip(&page)
                .filter(|(x, y)| x != y)
                .count();
            let ok = phases.iter().all(|&p| p == if distinct { 64 } else { 0 })
                && reset
                && errors == 0
                && answer == b"\x1b[1;4R"
                && nr - reads == data.len() as u64
                && nl == lost
                && nf == full;
            println!(
                "{}\t{}\tSGR-{id}\t{}\t{}\t{}\t{}\t{errors}\t{phases:?} reset={reset}\t\\x1b[1;4R\t{}\t{}",
                self.baud,
                self.mode,
                data.len(),
                nr - reads,
                nl - lost,
                nf - full,
                escaped(&answer),
                if ok { "PASS" } else { "DIFF" }
            );
        }
    }
    fn loads(&self, mut check: impl FnMut(&str, &[u8], usize, usize, &[u8], &[u8])) {
        for kind in [
            "plain",
            "redraw",
            "erase",
            "reports",
            "art",
            "lines",
            "editor",
            "editor-paced",
            "CP437-high",
            "CP437-high-paced",
        ] {
            if self.mode == 'v' && (kind == "art" || kind.starts_with("CP437-")) {
                continue;
            }
            let mut page = self.m.dvi().unwrap().text();
            let mut wire = vec![];
            let mut reply = vec![];
            let (r, c) = match kind {
                "editor" | "editor-paced" => {
                    wire.extend_from_slice(b"\x1b[H\x1b[2J");
                    for (row, s) in [
                        (1, " GTDVI   editor     NEWS.DO"),
                        (2, "The first line"),
                        (3, "The second line"),
                        (22, "[ Read 2 lines ]"),
                        (23, "^G Help    ^O Write Out    ^W Search    ^K Cut"),
                        (24, "^X Exit    ^R Read File    ^V Next      ^U Paste"),
                    ] {
                        wire.extend_from_slice(format!("\x1b[{row};1H\x1b[K").as_bytes());
                        for (i, x) in s.bytes().enumerate() {
                            if ((row == 1 || row == 22) && i == 0) || x == b'^' {
                                wire.extend_from_slice(b"\x1b[7m");
                            }
                            wire.push(x);
                            if ((row == 1 || row == 22) && i + 1 == s.len())
                                || (i > 0 && s.as_bytes()[i - 1] == b'^')
                            {
                                wire.extend_from_slice(b"\x1b[0m");
                            }
                        }
                        put(&mut page, row, 1, s.as_bytes());
                    }
                    wire.extend_from_slice(b"\x1b[2;1H");
                    (2, 1)
                }
                "plain" => {
                    for i in 0..1600 {
                        wire.push(b'A' + (i % 23) as u8);
                    }
                    put(&mut page, 1, 1, &wire);
                    wire.push(b'!');
                    put(&mut page, 21, 1, b"!");
                    (21, 2)
                }
                "lines" => {
                    let height = if self.mode == 'v' || self.m.peek_memory(0xf63d) != 0 {
                        24
                    } else {
                        25
                    };
                    for i in 1..=70 {
                        let s = format!("Line {i:02} {}", "abcdefgh".repeat(5));
                        wire.extend_from_slice(s.as_bytes());
                        if i < 70 {
                            wire.extend_from_slice(b"\r\n");
                        }
                        if i > 70 - height {
                            put(&mut page, i + height - 70, 1, s.as_bytes());
                        }
                    }
                    (height, 49)
                }
                "reports" => {
                    for i in 0..120 {
                        let r = i % 20 + 1;
                        wire.extend_from_slice(format!("\x1b[{r};75H\x1b[6n").as_bytes());
                        reply.extend_from_slice(format!("\x1b[{r};75R").as_bytes());
                    }
                    (20, 75)
                }
                "CP437-high" | "CP437-high-paced" => {
                    wire.extend(128..=255);
                    put(&mut page, 1, 1, include_bytes!("../cp437.bin"));
                    (2, 49)
                }
                "art" => {
                    for y in 1..=22 {
                        wire.extend_from_slice(format!("\x1b[{y};1H\x1b[1;36;40m").as_bytes());
                        let (source, native) = match y {
                            1 => ([0xda, 0xc4, 0xbf], [0xf0, 0xf1, 0xf2]),
                            22 => ([0xc0, 0xc4, 0xd9], [0xf6, 0xf1, 0xf7]),
                            _ => ([0xb3, 0xb0, 0xb3], [0xf5, 0x8c, 0xf5]),
                        };
                        let line = |[left, fill, right]: [u8; 3]| {
                            let mut row = [fill; 76];
                            row[0] = left;
                            row[75] = right;
                            row
                        };
                        wire.extend(line(source));
                        put(&mut page, y, 1, &line(native));
                    }
                    (22, 77)
                }
                _ => {
                    for y in 1..=22 {
                        let title =
                            format!("{y:02}  GTDVI    record {y:02}  {}", "0123456789".repeat(4));
                        let clear = if kind == "erase" { "\x1b[2K" } else { "" };
                        wire.extend_from_slice(
                            format!(
                                "\x1b[{y};1H{clear}\x1b[7m{}\x1b[0m{}",
                                &title[..2],
                                &title[2..]
                            )
                            .as_bytes(),
                        );
                        put(&mut page, y, 1, title.as_bytes());
                    }
                    wire.extend_from_slice(b"\x1b[22;2H");
                    (22, 2)
                }
            };
            check(kind, &wire, r, c, &page, &reply);
        }
    }
}
