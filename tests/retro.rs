// Optional public, read-only BBS test or offline PETDVI capture replay.
use super::*;
use model100_session::modem::Modem;
use std::{
    thread,
    time::{Duration, Instant},
};

fn live(m: &mut Machine) {
    let mut modem = Modem::new(true, false);
    type_line(m, "ATDT BBS.RETROCAMPUS.COM:23");
    let one = FileImport::text_key('1').unwrap().0;
    for needle in ["SELECT A SYSTEM", "Games", "NPR News"] {
        let deadline = Instant::now() + Duration::from_secs(28);
        // Wait for the rest of the artwork before making a selection.
        let mut reads = m.audit_counts().0;
        let mut idle = Instant::now();
        loop {
            modem.poll(m, true);
            run(m, 12288);
            thread::sleep(Duration::from_millis(5));
            let now = m.audit_counts().0;
            if reads != now {
                reads = now;
                idle = Instant::now();
            } else if idle.elapsed() >= Duration::from_millis(1500)
                && m.dvi()
                    .unwrap()
                    .text()
                    .windows(needle.len())
                    .any(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "waiting for {needle}: {}",
                String::from_utf8_lossy(&m.dvi().unwrap().text())
            );
        }
        println!("Found {needle} {:?}", m.audit_counts());
        if needle != "NPR News" {
            m.set_key(one, true);
            run(m, 147456);
            m.set_key(one, false);
        }
    }
}

pub(super) fn start(base: Machine) {
    if !Path::new("retro.live").exists() {
        replay(&base);
        return;
    }
    let mut m = base;
    connect(&mut m, 'p');
    assert_eq!(m.dvi().unwrap().columns(), 40);
    m.set_serial_line(Some(
        SerialLineSettings::new(2400, 8, SerialParity::None, 1).unwrap(),
    ));
    live(&mut m);
    check_news(&m);
}

fn replay(base: &Machine) {
    let captures: Vec<_> = (0..3)
        .map(|i| fs::read(format!("pet-retrocampus-23-replay-{i}.bin")).unwrap())
        .collect();
    let mut reference = Vec::new();
    for baud in [2400, 4800, 9600] {
        let mut m = base.clone();
        connect_stat(&mut m, 'p', baud, false);
        m.set_serial_line(Some(
            SerialLineSettings::new(baud, 8, SerialParity::None, 1).unwrap(),
        ));
        assert_eq!(m.peek_memory(0xff42), 0);
        assert_eq!(m.dvi().unwrap().columns(), 40);
        for (i, data) in captures.iter().enumerate() {
            let (reads, lost, full) = m.audit_counts();
            let reply = feed(&mut m, data);
            let (nr, nl, nf) = m.audit_counts();
            let counts = (nr - reads, nl - lost, nf - full);
            assert_eq!(counts.0 + counts.1 + counts.2, data.len() as u64);
            // Compare video RAM and cursor independently of the blink phase.
            let screen = (host_screen(&m), m.dvi().unwrap().audit_attributes());
            if baud == 2400 {
                reference.push(screen.clone());
            }
            let ok = counts == (data.len() as u64, 0, 0) && reply.is_empty() && screen == reference[i];
            println!("{} RetroCampus {baud} PETSCII capture {i}: {} bytes, {} overruns, {} full, screen_match={}",
                if ok { "PASS" } else { "DIFF" }, data.len(), counts.1, counts.2, screen == reference[i]);
            if baud <= 4800 {
                assert!(ok, "RetroCampus {baud} capture {i}");
            }
        }
        if baud == 2400 {
            check_news(&m);
        }
    }
}

fn check_news(m: &Machine) {
    let d = m.dvi().unwrap();
    if Path::new("frames").exists() {
        fs::write("frames/News", d.framebuffer()).unwrap();
    }
    let t = d.text();
    assert_eq!(&t[207..225], b"International News");
    assert_eq!(&t[327..335], b"CNN News");
    assert_eq!(&t[367..375], b"BBC News");
    assert_eq!(word(m, 0xf639), 0x0d18); // row 24, column 13
    let (reads, lost, full) = m.audit_counts();
    assert_eq!((lost, full), (0, 0));
    println!("PASS RetroCampus 2400 PETSCII 40 cols, International News at 6,8, {reads} bytes, cursor {:04x}",word(m, 0xf639));
}
