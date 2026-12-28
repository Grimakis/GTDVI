// Exercise the real Hayes data path at the hardware worker's 5 ms cadence.
use super::*;
use model100_session::modem::Modem;
use std::{
    io::{ErrorKind, Read, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};
struct Link {
    modem: Modem,
    peer: TcpStream,
    telnet: bool,
}
impl Link {
    fn dial(m: &mut Machine, telnet: bool, enabled: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let mut modem = Modem::new(telnet, enabled);
        let command = format!("ATDT {}", listener.local_addr().unwrap());
        if m.dvi().unwrap().columns() == 40 {
            // In MIX the normal PETSCII keyboard would send high-bit ATDT.
            fk(m, 6);
            fk(m, 6);
        }
        // Hold Shift across keyboard scans so the port separator is
        // always a colon, even when VT100 is checking the GRPH key.
        disk_line(m, &command);
        run(m, 100_000);
        let mut peer = None;
        for _ in 0..500 {
            modem.poll(m, true);
            run(m, 12288);
            if let Ok((stream, _)) = listener.accept() {
                peer = Some(stream);
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let peer = peer.expect("Hayes dial");
        peer.set_nodelay(true).unwrap();
        peer.set_nonblocking(true).unwrap();
        let mut link = Self {
            modem,
            peer,
            telnet,
        };
        assert!(link.pump(m, 200).is_empty());
        if m.dvi().unwrap().columns() == 40 {
            panel_has(m, "PETSCII MIX");
            return link;
        }
        assert!(crt(m).contains("CONNECT"), "{}", crt(m));
        if telnet {
            link.peer.write_all(&[255, 251, 0, 255, 253, 0]).unwrap();
            assert_eq!(link.pump(m, 40), [255, 253, 0, 255, 251, 0]);
        }
        link.exchange(m, b"\x1bc", b"");
        link
    }
    fn pump(&mut self, m: &mut Machine, ticks: usize) -> Vec<u8> {
        let mut answer = vec![];
        for _ in 0..ticks {
            self.modem.poll(m, true);
            run(m, 12288);
            let mut bytes = [0; 4096];
            match self.peer.read(&mut bytes) {
                Ok(0) => panic!("lost carrier"),
                Ok(n) => answer.extend_from_slice(&bytes[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => (),
                Err(e) => panic!("{e}"),
            }
        }
        answer
    }
    fn encode(&self, b: &[u8]) -> Vec<u8> {
        let mut wire = Vec::new();
        for &x in b {
            wire.push(x);
            if self.telnet && x == 255 {
                wire.push(x);
            }
        }
        wire
    }
    fn exchange(&mut self, m: &mut Machine, input: &[u8], expected: &[u8]) {
        self.exchange_ticks(m, input, expected, 100 + input.len() * 3 / 4);
    }
    fn exchange_ticks(&mut self, m: &mut Machine, input: &[u8], expected: &[u8], ticks: usize) {
        let wire = self.encode(input);
        self.peer.write_all(&wire).unwrap();
        let before = m.audit_counts();
        let answer = self.pump(m, ticks);
        let after = m.audit_counts();
        assert_eq!(
            after,
            (before.0 + input.len() as u64, before.1, before.2),
            "serial loss for {} bytes",
            input.len()
        );
        assert_eq!(answer, self.encode(expected), "unexpected bytes on network");
    }
    fn disk_upload(&mut self, m: &mut Machine, data: &[u8]) {
        // A remote receiver starts before the user has selected a file.
        press(m, 7, 6);
        run(m, 800_000);
        assert!(lcd(m).contains("Files RAM:"));
        self.exchange(m, b"ready to receive\r\nC", b"");
        key(m, 's');
        key(m, 'x');
        self.exchange(m, b"C", b"");
        assert!(m.rom_serial_flow());
        disk_line(m, "0:TESTX.DO");
        assert!(!m.rom_serial_flow());
        for (i, chunk) in data.chunks(128).enumerate() {
            let frame = packet(i as u8 + 1, chunk, true);
            // Allow time for FAT, directory and sector reads on drive 0.
            self.exchange_ticks(m, if i == 0 { b"CCC" } else { &[6] }, &frame, 500);
        }
        self.exchange(m, &[6], &[4]);
        self.exchange(m, &[6], &[]);
        assert!(lcd(m).contains("Transfer complete"), "{}", lcd(m));
        assert!(m.rom_serial_flow());
    }
    fn binary(&mut self, m: &mut Machine) {
        let mut co = vec![0, 144, 0, 1, 0, 144];
        co.extend(0..=255);
        let packets: Vec<_> = co
            .chunks(128)
            .enumerate()
            .map(|(n, data)| packet(n as u8 + 1, data, true))
            .collect();
        xstart(m, 'r', "RAM:FLOW.CO");
        assert!(!m.rom_serial_flow());
        self.exchange(m, b"", b"C");
        for p in &packets {
            self.exchange(m, p, &[6]);
        }
        self.exchange(m, &[4], &[6]);
        run(m, 1_000_000);
        file(m, b"FLOW  CO", &co);
        assert!(m.rom_serial_flow());
        xstart(m, 's', "FLOW.CO");
        assert!(!m.rom_serial_flow());
        for (i, p) in packets.iter().enumerate() {
            // Queued CRC requests must not replay the first block.
            self.exchange(m, if i == 0 { b"CCC" } else { &[6] }, p);
        }
        self.exchange(m, &[6], &[4]);
        self.exchange(m, &[6], &[]);
        run(m, 1_000_000);
        assert!(m.rom_serial_flow());
    }
}
pub(super) fn start(fixed: Machine) {
    // Report editor mismatches after exercising the binary transfers too.
    // Some controllers lack the per-row readback required by ANSI DCH.
    let mut editor_failures = 0;
    let mut pet = fixed.clone();
    connect(&mut pet, 'p');
    pet.set_serial_line(Some(
        SerialLineSettings::new(2400, 8, SerialParity::None, 1).unwrap(),
    ));
    grph(&mut pet);
    let mut board = Link::dial(&mut pet, false, false);
    board.exchange(&mut pet, b"\x93hit del/bksp", b"");
    assert_eq!(&pet.dvi().unwrap().text()[..12], b"HIT DEL/BKSP");
    disk_line(&mut pet, "aA");
    assert_eq!(board.pump(&mut pet, 100), b"A\xc1\r");
    drop(board);
    println!("PASS PETSCII MIX ASCII Dial to Hayes loopback and PETSCII reply at 2400");

    for mode in ['a', 'v'] {
        let mut m = fixed.clone();
        connect_stat(&mut m, mode, 9600, true);
        m.set_serial_line(Some(
            SerialLineSettings::new(9600, 8, SerialParity::None, 1).unwrap(),
        ));
        assert!(m.rom_serial_flow());
        let payload = [65; 450];
        download(&mut m, "0:TESTX.DO", &payload);
        for telnet in [false, true] {
            // With the option off, even ROM-generated XOFF and XON reach the peer.
            let mut control = m.clone();
            let mut legacy = Link::dial(&mut control, telnet, false);
            // Plain text keeps up at 9600. REP occupies the renderer
            // while the remaining bytes fill the ROM queue past 40.
            let mut burst = [b'A'; 64];
            burst[..7].copy_from_slice(b"X\x1b[255b");
            legacy.peer.write_all(&burst).unwrap();
            let controls = legacy.pump(&mut control, 250);
            assert_eq!(controls, [0x13, 0x11]);
            println!("PASS 9600 {mode} telnet={telnet} disabled forwards XOFF/XON");
            drop(legacy);
            let mut guest = m.clone();
            let mut link = Link::dial(&mut guest, telnet, true);
            let a = Audit {
                m: guest.clone(),
                baud: 9600,
                mode,
            };
            a.loads(|name, data, r, c, page, prefix| {
                if name.ends_with("-paced") {
                    return;
                }
                link.exchange(&mut guest, b"\x1bc", b"");
                let mut input = data.to_vec();
                input.extend_from_slice(b"\x1b[6n");
                let mut expected = prefix.to_vec();
                expected.extend_from_slice(format!("\x1b[{r};{c}R").as_bytes());
                link.exchange(&mut guest, &input, &expected);
                assert_eq!(guest.dvi().unwrap().text(), page, "{name}");
                println!("PASS 9600 {mode} telnet={telnet} {name}");
            });
            if guest.peek_memory(0xf63d) == 0 {
                press(&mut guest, 6, 5);
            }
            for profile in ["ansi", "vt100"] {
                link.exchange(&mut guest, b"\x1bc", b"");
                let mut frame = Vec::new();
                let before = editor_failures;
                for (i, (mut data, cursor)) in nano::steps(profile).enumerate() {
                    data.extend_from_slice(b"\x1b[6n");
                    link.exchange(&mut guest, &data, cursor);
                    let (action, wrong, ok) = nano::screen(&guest, i, &mut frame);
                    if wrong != 0 || !ok {
                        editor_failures += 1;
                        eprintln!("FAIL {mode} telnet={telnet} nano {profile} {i} {action} wrong={wrong} frame={ok}");
                    }
                }
                if before == editor_failures {
                    println!("PASS 9600 {mode} telnet={telnet} nano {profile}");
                }
            }
            link.disk_upload(&mut guest, &payload);
            println!("PASS 9600 {mode} telnet={telnet} XMODEM disk upload with early CRC requests");
            link.binary(&mut guest);
            link.exchange(
                &mut guest,
                &[&b"\x1bc"[..], &b"abcdefgh".repeat(800), b"\x1b[H\x1b[6n"].concat(),
                b"\x1b[1;1R",
            );
            println!("PASS 9600 {mode} telnet={telnet} XMODEM all bytes and flow restored");
        }
    }
    assert_eq!(editor_failures, 0, "Hayes editor frame mismatches");
}
