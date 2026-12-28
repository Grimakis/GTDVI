// Drive the guest through its keyboard. Isolated launcher fault tests
// in startup.rs also perturb cloned RAM snapshots after confirmation.
use model100_core::{Dvi, Machine, MachineConfig, MatrixKey, RamSize, RomImage, StopReason};
use model100_session::{FileImport, Playback};
use std::{env, fs, path::Path};

// History state in the last ten bytes before the DVI output ring.
const H_COUNT: u16 = 0xfcf6;
const H_SP: u16 = 0xfcfc;

const TEST_BAUD: u32 = if cfg!(feature = "paced9600") {
    9600
} else if cfg!(feature = "paced4800") {
    4800
} else {
    2400
};

fn run(machine: &mut Machine, cycles: u64) {
    assert_eq!(machine.run_cycles(cycles).reason, StopReason::BudgetReached);
}

fn press(machine: &mut Machine, column: u8, row: u8) {
    let key = MatrixKey::new(column, row).unwrap();
    machine.set_key(key, true);
    run(machine, 150_000);
    machine.set_key(key, false);
    run(machine, 300_000);
}

fn type_line(machine: &mut Machine, line: &str) {
    let import = FileImport::text(format!("{line}\n").as_bytes()).unwrap();
    let mut playback = Playback::new(import, machine);
    while !playback.update(machine) {
        run(
            machine,
            (playback.next_cycle() - machine.rtc_cycles()) as u64,
        );
    }
}

fn lcd(machine: &Machine) -> String {
    (0xfe00..0xff40)
        .map(|address| char::from(machine.peek_memory(address)))
        .collect()
}

fn key(machine: &mut Machine, letter: char) {
    let (key, _, _) = FileImport::text_key(letter).unwrap();
    machine.set_key(key, true);
    run(machine, 120_000);
    machine.release_keys();
    run(machine, 3_000_000);
}

fn hooks(machine: &Machine) -> [u16; 4] {
    // Timer instruction and first operand byte, CHGET, CHPUT, TERM F6.
    [0xf5ff, 0xfade, 0xfae2, 0xfb0c]
        .map(|a| u16::from_le_bytes([machine.peek_memory(a), machine.peek_memory(a + 1)]))
}

fn attach_dvi(machine: &mut Machine, path: &Path) {
    let mut dvi = Dvi::new(
        fs::read(path.join("m40.rom")).unwrap(),
        fs::read(path.join("m17.rom")).unwrap(),
    )
    .unwrap();
    dvi.mount(0, Some(fs::read(path.join("DVI.DAT")).unwrap()))
        .unwrap();
    machine.set_dvi(Some(dvi));
}

fn boot_dvi(machine: &mut Machine, path: &Path) {
    attach_dvi(machine, path);
    machine.reset();
    run(machine, 40_000_000);
    assert!(lcd(machine).contains("Select:"));
}

fn crt(machine: &Machine) -> String {
    String::from_utf8_lossy(&machine.dvi().unwrap().text())
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn command(machine: &mut Machine, line: &str) {
    type_line(machine, line);
    run(machine, 2_000_000);
}

fn enter_crt(machine: &mut Machine) {
    press(machine, 6, 7);
    command(machine, "SCREEN 1,1");
    command(machine, "WIDTH 80");
}

fn himem(m: &Machine) -> u16 {
    u16::from_le_bytes([m.peek_memory(0xf5f4), m.peek_memory(0xf5f5)])
}

fn check_disk(m: &Machine) {
    assert_eq!(himem(m), 58263);
    assert_eq!(m.peek_memory(0xf5ff), 0xc9);
    assert_eq!(hooks(m)[1..], [0xe71c, 0xe55b, 0x7ff3]);
    assert!(lcd(m).contains("Select:"), "{}", lcd(m));
}

fn start_disk(m: &mut Machine) {
    key(m, 'd');
    assert!(lcd(m).contains("DVI ready?"), "{}", lcd(m));
    key(m, 'y');
    run(m, 40_000_000);
    check_disk(m);
}

fn input(machine: &mut Machine, data: &[u8]) {
    assert_eq!(machine.receive_serial(data), data.len());
    run(machine, 4_000_000);
}

fn expect_output(machine: &mut Machine, expected: &[u8]) {
    let mut buffer = [0; 128];
    let length = machine.read_serial(&mut buffer);
    assert_eq!(&buffer[..length], expected, "serial output");
}

fn expect_cells(machine: &Machine, row: usize, col: usize, expected: &[u8]) {
    let dvi = machine.dvi().unwrap();
    assert_eq!(dvi.columns(), 80);
    let offset = (row - 1) * 80 + col - 1;
    assert_eq!(
        &dvi.text()[offset..offset + expected.len()],
        expected,
        "CRT row {row}, column {col}",
    );
}

// Protocol tests need different startup defaults without occupying a RAM
// file slot. Only the CONFIG_DEFAULTS bytes in the fixture change.
// The launch/reset suite separately boots the shipped ROM with real DIAL.DO.
fn start_profile(m: &mut Machine, mode: char, stat: &str) {
    let mut image = fs::read("switcher.rom").unwrap();
    let default = b"\x0168N1D\0\x01TERM=";
    let at = image.windows(default.len()).position(|w| w == default).unwrap();
    image[at] = "asvtp".find(mode).unwrap() as u8;
    image[at+7] = u8::from(mode != 'a');
    image[at+1..at+6].copy_from_slice(stat.as_bytes());
    if m.rex_bank() == 0 {
        m.fixture_rom(RomImage::new(image).unwrap());
    } else {
        m.profile_defaults(at, &image[at..at+8]);
    }
    m.set_serial_connected(true);
    key(m, 't');
    run(m, 8_000_000);
    panel_has(m, "F8 Exit");
    assert_eq!(hooks(m)[3], 0x7ff3);
    assert_eq!(himem(m), 58263);
}

fn serial_stat(baud: u32, flow: bool) -> &'static str {
    match (baud, flow) {
        (2400, false) => "68N1D",
        (2400, true) => "68N1E",
        (4800, false) => "78N1D",
        (4800, true) => "78N1E",
        (9600, false) => "88N1D",
        (9600, true) => "88N1E",
        _ => unreachable!(),
    }
}

fn connect_stat(m: &mut Machine, mode: char, baud: u32, flow: bool) {
    start_profile(m, mode, serial_stat(baud, flow));
}

fn connect(m: &mut Machine, mode: char) {
    connect_stat(m, mode, TEST_BAUD, false);
}

fn quit_terminal(m: &mut Machine) {
    fk(m, 8);
    panel_has(m, "The serial port will close.");
    key(m, 'y');
    run(m, 5_000_000);
    check_disk(m);
    assert_eq!(m.peek_memory(0xff43), 0);
}

fn restart(m: &mut Machine, mode: char) {
    quit_terminal(m);
    press(m, 6, 7);
    command(m, "CALL63012");
    connect(m, mode);
}

fn key_table(m: &Machine) -> Vec<u8> {
    (0xf789..0xf809).map(|a| m.peek_memory(a)).collect()
}

fn labels(m: &Machine, mode: &str) {
    let mut row = String::new();
    if !mode.is_empty() {
        if mode.starts_with("VT") {
            row.push_str("PF1       PF2       PF3       PF4       ");
        } else {
            row.push_str(&" ".repeat(40));
        }
        row.push_str("History   Menu      Files     F8 Exit   ");
    } else {
        row.push_str(&" ".repeat(80));
    }
    assert_eq!(m.peek_memory(0xf63d), if mode.is_empty() { 0 } else { 255 });
    assert_eq!(
        &m.dvi().unwrap().text()[1920..2000],
        row.as_bytes(),
        "label row: {}",
        String::from_utf8_lossy(&m.dvi().unwrap().text()[1920..2000])
    );
}

fn toggle(m: &mut Machine, mode: &str) {
    press(m, 6, 5); // physical LABEL
    run(m, 1_000_000);
    expect_output(m, b"");
    labels(m, mode);
}

fn packet(number: u8, data: &[u8], crc: bool) -> Vec<u8> {
    let mut bytes = vec![1, number, !number];
    bytes.extend(data);
    bytes.resize(131, 26);
    if crc {
        let mut value = 0u16;
        for &b in &bytes[3..] {
            value ^= u16::from(b) << 8;
            for _ in 0..8 {
                value = (value << 1) ^ if value & 0x8000 != 0 { 0x1021 } else { 0 };
            }
        }
        bytes.extend(value.to_be_bytes());
    } else {
        bytes.push(bytes[3..].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
    }
    bytes
}
fn peer(m: &mut Machine, send: &[u8], expected: &[u8]) {
    assert_eq!(m.receive_serial(send), send.len());
    run(m, 2_500_000);
    let mut out = [0; 512];
    let n = m.read_serial(&mut out);
    assert_eq!(&out[..n], expected);
}
fn host_screen(m: &Machine) -> (Vec<u8>, u16, u8, u8) {
    (
        m.dvi().unwrap().text().to_vec(),
        word(m, 0xf639),
        m.peek_memory(0xf63d),
        m.peek_memory(0xf648),
    )
}
fn xstart(m: &mut Machine, dir: char, name: &str) {
    transfer(m, dir, name, 'x');
}
fn transfer(m: &mut Machine, dir: char, name: &str, protocol: char) {
    let before = m.dvi().map(|_| (host_screen(m), m.framebuffer()));
    press(m, 7, 6);
    run(m, 800_000);
    if let Some((host, pixels)) = before {
        assert!(lcd(m).contains("Files RAM:"), "{}", lcd(m));
        assert!(pixels != m.framebuffer());
        assert_eq!(host_screen(m), host);
    }
    key(m, dir);
    assert!(lcd(m).contains("F3 XMODEM-1K        F6 Kermit"));
    key(m, protocol);
    if name.contains(':') || name.contains(';') {
        disk_line(m, name);
    } else {
        type_line(m, name);
    }
    run(
        m,
        if protocol == 'a' {
            6_000_000
        } else {
            1_000_000
        },
    );
}
fn file_address(m: &Machine, name: &[u8; 8]) -> u16 {
    let slot = (0xf9ba..0xfa90u16)
        .step_by(11)
        .find(|&a| {
            m.peek_memory(a) & 128 != 0
                && (0..8).all(|i| m.peek_memory(a + 3 + i) == name[i as usize])
        })
        .unwrap();
    word(m, slot + 1)
}

fn file(m: &Machine, name: &[u8; 8], data: &[u8]) {
    let ptr = file_address(m, name);
    assert_eq!(
        (0..data.len())
            .map(|i| m.peek_memory(ptr + i as u16))
            .collect::<Vec<_>>(),
        data
    );
}
// Optional larger native file. Exercise insertion before existing DO/CO
// files. Only the known two-line test above is executed in the guest.
fn large_basic(m: &mut Machine, mut data: Vec<u8>) {
    let base = word(m, 0xf99a);
    let links: Vec<_> = model100_core::basic_lines(&data)
        .unwrap()
        .iter()
        .map(|l| (l.offset, l.next_offset))
        .collect();
    xstart(m, 'r', "RAM:LARGE.BA");
    peer(m, b"", b"C");
    for (i, chunk) in data.chunks(128).enumerate() {
        peer(m, &packet((i + 1) as u8, chunk, true), &[6]);
    }
    assert_eq!(m.receive_serial(&[4]), 1);
    run(m, 9_000_000);
    expect_output(m, &[6]);
    for &(from, to) in &links {
        data[from..from + 2].copy_from_slice(&(base + to as u16).to_le_bytes());
    }
    file(m, b"LARGE BA", &data);
    xstart(m, 's', "LARGE.BA");
    run(m, 6_000_000);
    for (i, chunk) in data.chunks(128).enumerate() {
        peer(
            m,
            if i == 0 { b"C" } else { &[6] },
            &packet((i + 1) as u8, chunk, true),
        );
    }
    peer(m, &[6], &[4]);
    peer(m, &[6], &[]);
    println!(
        "PASS optional .BA, {} bytes and {} links",
        data.len(),
        links.len()
    );
}

fn xmodem(mut m: Machine) {
    if m.rex_bank() == 0 {
        for name in ["R:NEWS", "RAM:RAM:A", "1;NEWS"] {
            let mut check = m.clone();
            xstart(&mut check, 'r', name);
            peer(&mut check, b"", b"");
            let screen = lcd(&check);
            assert!(screen.contains("Unsupported device"), "{screen}");
        }
    }
    let mut co = vec![0, 0x90, 250, 0, 0, 0x90];
    co.extend(6..=255);
    xstart(&mut m, 'r', "RAM:TEST.CO");
    peer(&mut m, b"", b"C");
    let first = packet(1, &co[..128], true);
    let second = packet(2, &co[128..], true);
    let mut bad = first.clone();
    bad[30] ^= 1;
    peer(&mut m, &bad, &[21]);
    peer(&mut m, &[4], &[21]);
    peer(&mut m, &second, &[21]);
    peer(&mut m, &first, &[6]);
    peer(&mut m, &first, &[6]);
    peer(&mut m, &second, &[6]);
    peer(&mut m, &[4], &[6]);
    file(&m, b"TEST  CO", &co);
    xstart(&mut m, 'r', "NOTE");
    peer(&mut m, b"", b"C");
    let text = b"Hello from XMODEM!\r\n";
    peer(&mut m, &packet(1, text, true), &[6]);
    peer(&mut m, &[4], &[6]);
    file(&m, b"NOTE  DO", &[&text[..], &[26]].concat());
    file(&m, b"TEST  CO", &co);
    xstart(&mut m, 's', "TEST.CO");
    // A receiver banner and repeated CRC requests can straddle block 1.
    peer(&mut m, b"ready to receive\r\nCCC", &first);
    peer(&mut m, &[21], &first);
    peer(&mut m, &[6], &second);
    peer(&mut m, &[6], &[4]);
    peer(&mut m, &[21], &[4]);
    peer(&mut m, &[6], &[]);
    xstart(&mut m, 's', "ram:NOTE.DO");
    peer(&mut m, &[21], &packet(1, text, false));
    peer(&mut m, &[6], &[4]);
    peer(&mut m, &[6], &[]);
    if m.rex_bank() == 8 && Path::new("fixture.ba").exists() {
        large_basic(&mut m, fs::read("fixture.ba").unwrap());
        file(&m, b"NOTE  DO", &[&text[..], &[26]].concat());
        file(&m, b"TEST  CO", &co);
    }
    let before = (0xf9ba..0xfaa0)
        .map(|a| m.peek_memory(a))
        .collect::<Vec<_>>();
    xstart(&mut m, 'r', "NOTE");
    peer(&mut m, b"", b"");
    let screen = lcd(&m);
    assert!(screen.contains("File exists"), "{screen}");
    xstart(&mut m, 'r', "ABORT");
    peer(&mut m, b"", b"C");
    peer(&mut m, &first, &[6]);
    peer(&mut m, &[24, 24], &[]);
    xstart(&mut m, 'r', "CANCEL");
    peer(&mut m, b"", b"C");
    press(&mut m, 6, 3);
    peer(&mut m, b"", &[24, 24]);
    xstart(&mut m, 'r', "BAD.CO");
    peer(&mut m, b"", b"C");
    peer(&mut m, &first, &[6]);
    peer(&mut m, &[4], &[24, 24]);
    assert_eq!(
        (0xf9ba..0xfaa0)
            .map(|a| m.peek_memory(a))
            .collect::<Vec<_>>(),
        before
    );
    if m.rex_bank() == 0 {
        xstart(&mut m, 'r', "SUM");
        peer(&mut m, b"", b"C");
        run(&mut m, 31_000_000);
        expect_output(&mut m, &[67, 67, 21]);
        peer(&mut m, &packet(1, text, false), &[6]);
        peer(&mut m, &[4], &[6]);
        file(&m, b"SUM   DO", &[&text[..], &[26]].concat());
    }
    peer(&mut m, b"\r\nONLINE", b"");
    let screen = crt(&m);
    assert!(screen.contains("ONLINE"), "{screen}");
    quit_terminal(&mut m);
    assert!(lcd(&m).contains("TEST.CO"));
    assert!(lcd(&m).contains("NOTE"));
    file(&m, b"TEST  CO", &co);
    file(&m, b"NOTE  DO", &[&text[..], &[26]].concat());
    println!("PASS XMODEM CRC and checksum, retries, cancel, .CO and .DO round trips");
}

fn word(m: &Machine, a: u16) -> u16 {
    u16::from_le_bytes([m.peek_memory(a), m.peek_memory(a + 1)])
}
fn workspace(m: &Machine) -> Vec<u8> {
    (word(m, 0xf99a)..word(m, 0xfbae))
        .map(|a| m.peek_memory(a))
        .collect()
}
fn ba_transfer(mut m: Machine) {
    key(&mut m, 'q');
    command(&mut m, "10 PRINT 12345");
    command(&mut m, "20 PRINT 54321");
    let mut incoming = workspace(&m);
    let lines = model100_core::basic_lines(&incoming).unwrap();
    assert_eq!(lines.len(), 2);
    let links: Vec<_> = lines.iter().map(|l| (l.offset, l.next_offset)).collect();
    // Pretend the source machine stored the file at another address.
    for &(from, to) in &links {
        incoming[from..from + 2].copy_from_slice(&(0x9400 + to as u16).to_le_bytes());
    }
    command(&mut m, "NEW");
    command(&mut m, "30 PRINT 4567");
    command(&mut m, "CALL63012");
    let mut work = workspace(&m);
    let base = word(&m, 0xf99a);
    let len = incoming.len() as u16;
    assert_eq!(model100_core::basic_lines(&work).unwrap().len(), 1);
    connect(&mut m, 's');
    let mut bad = incoming.clone();
    bad[links[1].0 + 2..links[1].0 + 4].copy_from_slice(&5u16.to_le_bytes());
    xstart(&mut m, 'r', "BAD.BA");
    peer(&mut m, b"", b"C");
    peer(&mut m, &packet(1, &bad, true), &[6]);
    peer(&mut m, &[4], &[24, 24]);
    assert_eq!(workspace(&m), work);
    xstart(&mut m, 'r', "RAM:DEMO.BA");
    peer(&mut m, b"", b"C");
    peer(&mut m, &packet(1, &incoming, true), &[6]);
    peer(&mut m, &[4], &[6]);
    for &(from, to) in &links {
        incoming[from..from + 2].copy_from_slice(&(base + to as u16).to_le_bytes());
    }
    file(&m, b"DEMO  BA", &incoming);
    assert_eq!(word(&m, 0xf99a), base + len);
    let new_link = u16::from_le_bytes([work[0], work[1]]) + len;
    work[0..2].copy_from_slice(&new_link.to_le_bytes());
    assert_eq!(workspace(&m), work);
    xstart(&mut m, 's', "demo.ba");
    peer(&mut m, b"C", &packet(1, &incoming, true));
    peer(&mut m, &[6], &[4]);
    peer(&mut m, &[6], &[]);
    quit_terminal(&mut m);
    assert!(lcd(&m).contains("DEMO.BA"), "{}", lcd(&m));
    press(&mut m, 6, 7);
    command(&mut m, "RUN");
    let screen = crt(&m);
    assert!(screen.contains("4567"), "{screen}");
    disk_line(&mut m, "RUN \"DEMO.BA\"");
    run(&mut m, 2_000_000);
    let screen = crt(&m);
    assert!(
        screen.contains("12345") && screen.contains("54321"),
        "{screen}"
    );
    println!("PASS native .BA round trip, relocation, unsaved BASIC and RUN");
}

fn profiles(mut m: Machine) {
    for mode in ['v', 't'] {
        dec(m.clone(), mode);
    }
    ba_transfer(m.clone());
    connect(&mut m, 's');

    zmodem(m.clone());
    xmodem(m.clone());
    let banner = crt(&m);
    assert!(banner.starts_with("DUMB ACTIVE"), "{banner}");
    press(&mut m, 5, 6);
    expect_output(&mut m, b"");
    key(&mut m, 'a');
    expect_output(&mut m, b"a");
    input(&mut m, b"AB\x1b[6n\xc4C\r\nTest");
    expect_output(&mut m, b"");

    {
        labels(&m, "DUMB");
        let mut scroll = m.clone();
        input(&mut scroll, &b"TEXT\r\n".repeat(30));
        labels(&scroll, "DUMB");
        expect_cells(&scroll, 23, 1, b"TEXT");
        toggle(&mut m, "");
        toggle(&mut m, "DUMB");
        expect_cells(&m, 1, 1, b"AB[6nC");
        expect_cells(&m, 2, 1, b"Test");
    }
    restart(&mut m, 'a');
    let mut unload = m.clone();
    quit_terminal(&mut unload);
    press(&mut unload, 6, 7);
    command(&mut unload, "CALL63012");
    key(&mut unload, 'u');
    key(&mut unload, 'y');
    run(&mut unload, 5_000_000);
    assert_eq!(himem(&unload), 62960);
    assert_eq!(hooks(&unload)[3], 0x7ff3);
    input(&mut m, b"\x1b[4;6HHELLO\x1b[6n");

    expect_output(&mut m, b"\x1b[4;11R");
}

fn auto_off(mut m: Machine) {
    let timeout = m.peek_memory(0xf657);
    assert!(timeout > 1);
    let bank = m.rex_bank();
    // Advance the ROM timer dividers to just before a countdown tick.
    // Leave eight interrupts for the terminal polling loop to run.
    let tick = |m: &mut Machine, count: u8, expected: u8| {
        let mut ram = m.battery_ram().to_vec();
        ram[0xf92f - 0x8000..=0xf931 - 0x8000].copy_from_slice(&[8, 1, count]);
        assert!(m.restore_battery_ram(&ram));
        run(m, 500_000);
        assert_eq!(m.peek_memory(0xf930), 12, "timer tick");
        assert_eq!(m.peek_memory(0xf932), 0, "power-off requested");
        assert_eq!(m.peek_memory(0xf931), expected);
        assert_eq!(m.peek_memory(0xf657), timeout);
        assert_eq!(m.rex_bank(), bank);
    };
    assert_eq!(m.peek_memory(0xf931), 0, "switcher waiting in CHGET");
    tick(&mut m, 0, 0);
    connect(&mut m, 'a');
    tick(&mut m, 1, 0);
    fk(&mut m, 6);
    tick(&mut m, 1, 0);
    fk(&mut m, 8);

    let mut editor = m.clone();
    download(&mut editor, "RAM:IDLE.DO", b"abc");
    manage(&mut editor, 1, 0, "IDLE.DO");
    fk(&mut editor, 4);
    run(&mut editor, 4_000_000);
    panel_has(&editor, "abc");
    assert_eq!(editor.peek_memory(0xf931), 0, "TEXT waiting in CHGET");
    tick(&mut editor, 0, 0);

    quit_terminal(&mut m);
    assert_eq!(m.peek_memory(0xf931), timeout);
    tick(&mut m, timeout, timeout - 1);
    println!("PASS idle auto-off prevention and MENU timeout bank {bank}");
}

fn label_scroll(base: &Machine) {
    for mode in ['a', 's', 'v', 't', 'p'] {
        let mut m = base.clone();
        connect(&mut m, mode);
        let mut lines = Vec::new();
        for n in 1..=28 {
            if n > 1 {
                lines.push(13);
                if mode != 'p' {
                    lines.push(10);
                }
            }
            lines.extend(format!("{n:02}").bytes());
        }
        for visible in [true, false] {
            if (m.peek_memory(0xf63d) != 0) != visible {
                press(&mut m, 6, 5);
                run(&mut m, 1_000_000);
            }
            assert_eq!(m.peek_memory(0xf63d) != 0, visible);
            let height = if visible || matches!(mode, 'v' | 't') { 24 } else { 25 };
            let width = m.dvi().unwrap().columns();
            let before = m.dvi().unwrap().text();
            // Pace short lines so a slow DVI scroll cannot fill the receive queue.
            for part in lines.chunks(16) {
                input(&mut m, part);
            }
            let page = m.dvi().unwrap().text();
            for row in 0..height {
                let n = 29 - height + row;
                assert_eq!(&page[row * width..][..2], format!("{n:02}").as_bytes(),
                           "{mode} LABEL {visible} row {}", row + 1);
            }
            assert_eq!(&page[height * width..], &before[height * width..]);
            if mode == 'a' {
                // Alternate an implicit wrap at the final CP437 cell and CRLF.
                input(&mut m, b"\r\x1b[7m\x1b[80G\xc4X\x1b[0m\r\nY");
                expect_cells(&m, height - 2, 80, &[0xf1]);
                expect_cells(&m, height - 1, 1, b"X");
                expect_cells(&m, height, 1, b"Y");
            }
        }
    }
    println!("PASS scrolling with LABEL shown and hidden, bank {}", base.rex_bank());
}

fn direct_output(base: &Machine) {
    label_scroll(base);
    for mode in ['a', 's', 'v', 't'] {
        let mut m = base.clone();
        connect(&mut m, mode);
        input(&mut m, b"Hello");
        expect_cells(&m, 1, 1, b"Hello");
        assert_eq!(word(&m, 0xf639), 0x0601);
        assert_eq!(word(&m, 0xf642), 0x0601);
        assert_eq!(m.peek_memory(0xf788), 5);
        // A ROM backspace after direct text must use the same cursor.
        input(&mut m, b"\x08!\r\nNext");
        expect_cells(&m, 1, 1, b"Hell!");
        expect_cells(&m, 2, 1, b"Next");
        assert_eq!(word(&m, 0xf639), 0x0502);
        assert_eq!(word(&m, 0xf642), 0x0502);
        if mode == 'a' || mode == 'v' {
            peer(&mut m, b"X\x1b[60bEND\x1b[6n", b"\x1b[2;69R");
            expect_cells(&m, 2, 66, b"END");
            // Restore both style and position before handing back to the ROM.
            input(&mut m, b"\x1b[3;7H\x1b7\x1b[7m\x1b[H\x1b8");
        } else if mode == 't' {
            input(&mut m, &[27, b'Y', 31 + 3, 31 + 7]);
        } else {
            continue;
        }
        assert_eq!(word(&m, 0xf639), 0x0703);
        assert_eq!(word(&m, 0xf642), 0x0703);
        assert_eq!(m.peek_memory(0xf788), 6);
        input(&mut m, b"\x08!");
        expect_cells(&m, 3, 6, b"!");
    }
    println!("PASS direct text, ROM cursor handoff and repeat bank {}", base.rex_bank());
}

fn terminal(mut machine: Machine) {
    let mut hidden = machine.clone();
    start_profile(&mut hidden, 'a', "87E1D");
    panel_has(&hidden, "9600  7E1");
    fk(&mut hidden, 7);
    fk(&mut hidden, 6);
    fk(&mut hidden, 2);
    panel_has(&hidden, "needs 8-bit STAT");
    println!("PASS 7-bit STAT blocks binary transfer");
    connect(&mut machine, 'a');
    labels(&machine, "");
    let mut ansi = machine.clone();
    input(&mut ansi, b"\x1b[25;4H\x1b7");
    toggle(&mut ansi, "ANSI-BBS");
    input(&mut ansi, b"\x1b8\x1b[6n\x1b[25;5H\x1b[6n");
    expect_output(&mut ansi, b"\x1b[24;4R\x1b[24;5R");
    labels(&ansi, "ANSI-BBS");
    toggle(&mut ansi, "");
    input(&mut ansi, b"\x1b[25;5H\x1b[6n");
    expect_output(&mut ansi, b"\x1b[25;5R");
    let mut redraw = machine.clone();
    // A sustained screen repaint mixes cursor addressing, SGR and text.
    let mut data = String::new();
    for row in 1..=20 {
        data.push_str(&format!(
            "\x1b[{row};1H\x1b[0;7m{row:02}\x1b[0;10m Text and attributes"
        ));
    }
    assert_eq!(redraw.receive_serial(data.as_bytes()), data.len());
    run(&mut redraw, 15_000_000);
    for row in 1..=20 {
        expect_cells(
            &redraw,
            row,
            1,
            format!("{row:02} Text and attributes").as_bytes(),
        );
    }
    expect_cells(&machine, 1, 1, b"ANSI-BBS ACTIVE   F8: EXIT TO MENU");
    input(&mut machine, b"\x1b[6n");
    expect_cells(&machine, 1, 1, b"                                    ");
    expect_output(&mut machine, b"\x1b[1;1R");
    input(&mut machine, b"\x1b[2J\x1b[5;74HHELLO\x1b[6n");
    expect_cells(&machine, 5, 74, b"HELLO");
    expect_output(&mut machine, b"\x1b[5;79R");

    input(&mut machine, b"\x1b[10;79HABCD\x1b[999;999H\x1b[6n");
    expect_cells(&machine, 10, 79, b"AB");
    expect_cells(&machine, 11, 1, b"CD");
    expect_output(&mut machine, b"\x1b[25;80R");

    input(
        &mut machine,
        b"\x1b[12;5H\xda\xc4\xbf\x1b[7mR\x1b[0mN\x1b[2D\x1b[K",
    );
    expect_cells(&machine, 12, 5, b"\xf0\xf1\xf2  ");
    input(&mut machine, b"\x1b[12;5H1234\x1b[2D\x1b[1K");
    expect_cells(&machine, 12, 5, b"   4");
    input(&mut machine, b"\x1b[2K");
    expect_cells(&machine, 12, 5, b"    ");
    input(&mut machine, b"\x1b[12;5HABC\x1b[12;6H\x1b[1J");
    expect_cells(&machine, 5, 74, b"     ");
    expect_cells(&machine, 12, 5, b"  C");

    input(&mut machine, b"\x1b[13;5H\x1b[7mR\x1b[0mR\x1b[12;6H");
    expect_cells(&machine, 13, 5, b"RR");
    // Require complementary pixels in every sampled phase. A blinking
    // glyph is not steady contrast, even if it looks different once.
    for _ in 0..4 {
        let pixels = machine.dvi().unwrap().framebuffer();
        for y in 96..104 {
            for x in 32..40 {
                let i = y * 640 + x;
                assert_ne!(pixels[i], pixels[i + 8], "expected inverse in row 13");
            }
        }
        run(&mut machine, 500_000);
    }

    press(&mut machine, 5, 6); // Up arrow
    run(&mut machine, 1_000_000);
    expect_output(&mut machine, b"\x1b[A");

    fk(&mut machine, 8);
    input(&mut machine, b"BACK");
    expect_cells(&machine, 12, 6, b"BACK");
    local_key(&mut machine, '!');
    restart(&mut machine, 'a');
    input(&mut machine, b"\x1b[6n");
    expect_output(&mut machine, b"\x1b[1;1R");
}

fn dec(mut m: Machine, mode: char) {
    connect(&mut m, mode);
    let display = crt(&m);
    let title = if mode == 'v' {
        "VT100 ACTIVE"
    } else {
        "VT52 ACTIVE"
    };
    assert!(display.starts_with(title), "{display}");
    let cells = expect_cells;
    press(&mut m, 7, 0);
    expect_output(&mut m, if mode == 'v' { b"\x1bOP" } else { b"\x1bP" });
    {
        let name = if mode == 'v' { "VT100" } else { "VT52" };
        labels(&m, name);
        toggle(&mut m, "");
        toggle(&mut m, name);
        let mut editor = m.clone();
        // Full-width status bars, a body and a final edit after the redraw.
        let mut data = Vec::new();
        for row in 1..=24 {
            if mode == 'v' {
                data.extend(format!("\x1b[{row};1H\x1b[7m").bytes());
            } else {
                data.extend([27, b'Y', 31 + row, 32]);
            }
            let label = format!("Line {row:02}");
            data.extend(format!("{label:<80}").bytes());
            if mode == 'v' {
                data.extend(b"\x1b[m");
            }
        }
        if mode == 'v' {
            data.extend(b"\x1b[3;1Hedit");
        } else {
            data.extend(b"\x1bY\" edit");
        }
        for chunk in data.chunks(800) {
            assert_eq!(editor.receive_serial(chunk), chunk.len());
            run(&mut editor, 12_000_000);
        }
        labels(&editor, name);
        for row in 1..=24 {
            let label = if row == 3 {
                "edit 03".to_string()
            } else {
                format!("Line {row:02}")
            };
            expect_cells(&editor, row, 1, label.as_bytes());
        }
    }
    if mode == 't' {
        input(&mut m, b"\x1bY&~AB");
        cells(&m, 7, 80, b"B");
        input(&mut m, b"\x1bZ\x1bY!");
        expect_output(&mut m, b"\x1b/Z");
        input(&mut m, b"#TEST\x1bD\x1bK\x1bA!\x1bH\x1bFpr\x1bGx");
        cells(&m, 2, 4, b"TES ");
        cells(&m, 1, 7, b"!");
        cells(&m, 1, 1, b"--x");
        press(&mut m, 5, 6);
        expect_output(&mut m, b"\x1bA");
        input(&mut m, b"\x1b<");
    }
    input(&mut m, b"\x1b[20h");
    press(&mut m, 6, 7);
    expect_output(&mut m, b"\r\n");
    input(&mut m, b"\x1b[20l");
    input(&mut m, b"\x1b[c\x1b[5n\x1b[?1h");
    expect_output(&mut m, b"\x1b[?1;0c\x1b[0n");
    if mode == 'v' {
        let mut resumed = m.clone();
        let before = {
            input(&mut resumed, b"\x1b[7m\x1b[9;12HREMOTE\x1b[");
            let host = host_screen(&resumed);
            let mut cancel = resumed.clone();
            press(&mut cancel, 7, 6);
            run(&mut cancel, 800_000);
            press(&mut cancel, 6, 5);
            press(&mut cancel, 6, 3);
            run(&mut cancel, 1_000_000);
            assert!(lcd(&cancel).contains("Cancelled"), "{}", lcd(&cancel));
            assert_eq!(host_screen(&cancel), host);
            host
        };
        xstart(&mut resumed, 'r', "HELLO");
        peer(&mut resumed, b"", b"C");
        peer(&mut resumed, &packet(1, b"Hi", true), &[6]);
        peer(&mut resumed, &[4], &[6]);
        {
            assert_eq!(host_screen(&resumed), before);
            assert!(lcd(&resumed).contains("Blocks 0001"), "{}", lcd(&resumed));
            assert!(lcd(&resumed).contains("Transfer complete"));
            assert!(!lcd(&resumed).contains("Esc Cancel"));
            peer(&mut resumed, b"6n", b"\x1b[9;18R");
            println!(
                "PASS LCD prompts, cancel, progress, CRT contents, cursor and interrupted CSI"
            );
        }
        press(&mut resumed, 5, 6);
        expect_output(&mut resumed, b"\x1bOA");
        peer(&mut resumed, b"\x1b[2;4H\x1b[6n", b"\x1b[2;4R");
        {
            labels(&resumed, "VT100");
        }
    }
    press(&mut m, 5, 6);
    expect_output(&mut m, b"\x1bOA");
    input(&mut m, b"\x1b[?1l\x1b[4;4H\x1b[2J\x1b[6n");
    expect_output(&mut m, b"\x1b[4;4R");
    press(&mut m, 5, 6);
    expect_output(&mut m, b"\x1b[A");
    input(&mut m, b"\x1b)0\x0elqqk\x1b7\x0f\x1b[1;1H\x1b8x\x0fq");
    cells(&m, 4, 4, b"+--+|q");
    input(&mut m, b"\x1b[H\tB\x1b[3g\x1b[14G\x1bH\r\tT");
    cells(&m, 1, 9, b"B    T");
    input(
        &mut m,
        b"\x1b[2;1H2\x1b[3;1H3\x1b[4;1H4\x1b[5;1H5\x1b[2;4r\x1b[?6h\x1b[99;1H\nX\x1b[6n",
    );
    expect_output(&mut m, b"\x1b[3;2R");
    cells(&m, 2, 1, b"3");
    cells(&m, 3, 1, b"4");
    cells(&m, 4, 1, b"X");
    cells(&m, 5, 1, b"5");
    input(&mut m, b"\x1b[H\x1bMZ");
    cells(&m, 2, 1, b"Z");
    cells(&m, 3, 1, b"3");
    cells(&m, 4, 1, b"4");
    cells(&m, 5, 1, b"5");
    let (rows, cols) = (24, 80);
    input(&mut m, b"\x1b[?6l\x1b[r\x1b[HKEEP\x1b[999;999HA\x1b[6n");
    expect_output(&mut m, format!("\x1b[{rows};{cols}R").as_bytes());
    cells(&m, 1, 1, b"KEEP");
    cells(&m, rows, cols, b"A");
    {
        labels(&m, "VT100");
        toggle(&mut m, "");
        toggle(&mut m, "VT100");
    }
    input(&mut m, b"B\x1b[6n");
    expect_output(&mut m, format!("\x1b[{rows};2R").as_bytes());
    cells(&m, rows - 1, cols, b"A");
    cells(&m, rows, 1, b"B");
    {
        labels(&m, "VT100");
    }
    input(&mut m, b"\x1b[?7l\x1b[1;999HCD");
    cells(&m, 1, cols, b"D");
    input(&mut m, b"\x1b[?2l\x1bZ\x1bH\x1bJOK");
    expect_output(&mut m, b"\x1b/Z");
    cells(&m, 1, 1, b"OK ");
    {
        labels(&m, "VT52");
        assert!(lcd(&m).contains("VT52"));
        toggle(&mut m, "");
        input(&mut m, b"\x1b<");
        assert!(lcd(&m).contains("VT100"));
        labels(&m, "");
        toggle(&mut m, "VT100");
        toggle(&mut m, "");
    }
    fk(&mut m, 8);
    input(&mut m, b"BACK");
    cells(&m, 1, 3, b"BACK");
    fk(&mut m, 8);
    restart(&mut m, mode);
    input(&mut m, b"\x1bZ");
    expect_output(
        &mut m,
        if mode == 'v' {
            b"\x1b[?1;0c"
        } else {
            b"\x1b/Z"
        },
    );
    println!("PASS {title} {cols}x{rows}, bank {}", m.rex_bank());
}

// Both drives are private copies. Every byte crosses the emulated UART.
// Latch Shift before the key scan. Pressing both simultaneously can
// turn a drive prefix colon into a semicolon or drop Shift on PETSCII A.
fn disk_line(m: &mut Machine, line: &str) {
    disk_type(m, &format!("{line}\n"));
}
fn disk_type(m: &mut Machine, line: &str) {
    let shift = MatrixKey::new(8, 0).unwrap();
    for ch in line.chars() {
        let (key, shifted, graph) = FileImport::text_key(ch).unwrap();
        assert!(!graph);
        if shifted {
            m.set_key(shift, true);
            run(m, 65_000);
        }
        m.set_key(key, true);
        run(m, 140_000);
        m.set_key(key, false);
        if shifted {
            run(m, 65_000);
        }
        m.release_keys();
        run(m, 140_000);
    }
    run(m, 1_000_000);
}
fn check_peer(m: &mut Machine, send: &[u8], expected: &[u8]) {
    assert_eq!(m.receive_serial(send), send.len());
    let mut out = Vec::new();
    let limit = if send == [4] { 180 } else { 60 };
    for _ in 0..limit {
        run(m, 100_000);
        let mut buf = [0; 256];
        let n = m.read_serial(&mut buf);
        out.extend_from_slice(&buf[..n]);
        if out.len() >= expected.len() {
            break;
        }
    }
    assert_eq!(out, expected, "{}", crt(m));
}
fn start_disk_file(m: &mut Machine, path: &str) {
    xstart(m, 'r', path);
    check_peer(m, &[], b"C");
}
fn download(m: &mut Machine, path: &str, data: &[u8]) {
    start_disk_file(m, path);
    for (i, chunk) in data.chunks(128).enumerate() {
        let frame = packet((i + 1) as u8, chunk, true);
        if i == 1 {
            let mut bad = frame.clone();
            bad[27] ^= 1;
            check_peer(m, &bad, &[21]);
        }
        check_peer(m, &frame, &[6]);
        if i == 1 {
            check_peer(m, &frame, &[6]);
        }
    }
    check_peer(m, &[4], &[6]);
    run(m, 1_500_000);
}
fn upload(m: &mut Machine, path: &str, data: &[u8]) {
    xstart(m, 's', path);
    for (i, chunk) in data.chunks(128).enumerate() {
        let frame = packet((i + 1) as u8, chunk, true);
        check_peer(m, if i == 0 { b"C" } else { &[6] }, &frame);
        if i == 1 {
            check_peer(m, &[21], &frame);
        }
    }
    check_peer(m, &[6], &[4]);
    peer(m, &[6], &[]);
}
fn image(m: &Machine, drive: usize) -> &[u8] {
    m.dvi().unwrap().disk_image(drive).unwrap()
}
fn bin_data(unit: usize) -> Vec<u8> {
    let mut v = vec![0, 0xd0, 0, 1, 0, 0xd0];
    v.extend((0..=255u8).map(|b| b ^ (unit as u8)));
    v
}
fn disk_x(mut m: Machine) {
    let copy = image(&m, 0).to_vec();
    m.dvi_mut().unwrap().mount(1, Some(copy.clone())).unwrap();
    if m.rex_bank() == 0 {
        native_upload(m.clone());
    }
    connect(&mut m, 's');
    // CRC requests can arrive while the DVI is opening the first sector.
    // Exercise the entire upload and check for lost bytes and duplicate blocks.
    let mut early = m.clone();
    early.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let payload = [65; 450];
    download(&mut early, "0:HELLO.DO", &payload);
    xstart(&mut early, 's', "0:HELLO.DO");
    let (reads, lost, full) = early.audit_counts();
    for (i, part) in payload.chunks(128).enumerate() {
        check_peer(&mut early, if i == 0 { b"CCC" } else { &[6] }, &packet(i as u8 + 1, part, true));
        if i == 0 {
            run(&mut early, 500_000);
            expect_output(&mut early, &[]);
            assert_eq!(early.audit_counts(), (reads + 3, lost, full));
        }
    }
    check_peer(&mut early, &[6], &[4]);
    peer(&mut early, &[6], &[]);
    assert!(lcd(&early).contains("Transfer complete"));
    println!("PASS early XMODEM CRC requests during DVI open at {TEST_BAUD}");
    let free = word(&m, 0xfbb6);
    input(&mut m, b"REMOTE SESSION");
    let host = host_screen(&m);
    let before = key_table(&m);
    for unit in [0, 1] {
        let other = image(&m, 1 - unit).to_vec();
        let mut text = format!("HELLO{unit}\r\n").into_bytes();
        text.resize(256, 65);
        let mut basic = vec![13, 128, 10, 0, 0xa3, 32, 49, 50, 51, 52, 53, 0];
        for n in 20..65u8 {
            basic.extend([1, 128, n, 0, 0x8e, 32, 65, 66, 67, 68, 0]);
        }
        basic.extend([0, 0]);
        for (name, data) in [
            ("DATA.DO", text),
            ("TEST.BA", basic),
            ("BIN.CO", bin_data(unit)),
        ] {
            let path = format!("{unit}:{name}");
            download(&mut m, &path, &data);
            assert_eq!(host_screen(&m), host);
            assert!(lcd(&m).contains("Transfer complete"));
            upload(&mut m, &path, &data);
            assert_eq!(host_screen(&m), host);
            assert!(lcd(&m).contains("Transfer complete"));
            assert_eq!(word(&m, 0xfbb6), free);
            assert_eq!(image(&m, 1 - unit), other);
            let d = image(&m, unit);
            assert_eq!(&d[96000..96080], &d[96256..96336]);
            assert_eq!(&d[96000..96080], &d[96512..96592]);
            assert_eq!(&d[..6 * 2304], &copy[..6 * 2304]);
            assert_eq!(&d[92160..92256], &copy[92160..92256]);
        }
        println!("PASS drive {unit} direct .DO .BA .CO send/receive");
    }
    assert_eq!(key_table(&m), before);
    if m.rex_bank() == 0 {
        disk_failures(&m);
        big_disk(&m);
    }
    quit_terminal(&mut m);
    press(&mut m, 6, 7);
    for unit in [0, 1] {
        for cmd in [
            "NEW".to_string(),
            format!("10 OPEN \"{unit}:DATA.DO\" FOR INPUT AS 1"),
            "20 INPUT#1,A$".into(),
            "30 CLOSE".into(),
            "40 PRINT A$".into(),
            "CLS".into(),
            "RUN".into(),
            format!("RUN \"{unit}:TEST.BA\""),
            "CLEAR 256,52000".into(),
            format!("LOADM \"{unit}:BIN.CO\""),
        ] {
            disk_line(&mut m, &cmd);
            run(&mut m, 5_000_000);
        }
        let screen = crt(&m);
        assert!(
            screen.contains(&format!("HELLO{unit}"))
                && screen.contains("12345")
                && !screen.contains("Error"),
            "{screen}"
        );
        assert_eq!(
            (0xd000..0xd100)
                .map(|a| m.peek_memory(a))
                .collect::<Vec<_>>(),
            &bin_data(unit)[6..]
        );
    }
    println!("PASS Disk BASIC INPUT, RUN and LOADM on both units");
}
fn disk_failures(m: &Machine) {
    let mut trial = m.clone();
    let original = image(&trial, 1).to_vec();
    let mut protected = trial.clone();
    protected.dvi_mut().unwrap().protect(1);
    start_disk_file(&mut protected, "1:LOCKED.DO");
    check_peer(&mut protected, &packet(1, &[65; 128], true), &[6]);
    check_peer(&mut protected, &packet(2, &[66; 128], true), &[24, 24]);
    run(&mut protected, 2_000_000);
    assert!(lcd(&protected).contains("DVI drive error"), "{}", lcd(&protected));
    assert_eq!(image(&protected, 1), original);
    println!("PASS protected DVI rejected write with entire disk unchanged");
    xstart(&mut trial, 'r', "1:DATA.DO");
    run(&mut trial, 6_000_000);
    expect_output(&mut trial, &[]);
    assert!(lcd(&trial).contains("File exists"));
    assert_eq!(image(&trial, 1), original);
    start_disk_file(&mut trial, "1:ABORT.DO");
    for n in 1..=2 {
        check_peer(&mut trial, &packet(n, &[65; 128], true), &[6]);
    }
    // A sector was streamed but neither directory nor FAT was published.
    peer(&mut trial, &[24, 24], &[]);
    assert_eq!(&image(&trial, 1)[92160..96768], &original[92160..96768]);
    start_disk_file(&mut trial, "1:BAD.BA");
    check_peer(&mut trial, &packet(1, &[1, 128, 10, 0, 0], true), &[24, 24]);
    assert_eq!(&image(&trial, 1)[92160..96768], &original[92160..96768]);
    let mut full = original.clone();
    for start in [96000, 96256, 96512] {
        for b in &mut full[start..start + 80] {
            if *b == 255 {
                *b = 0xc1;
            }
        }
    }
    trial
        .dvi_mut()
        .unwrap()
        .mount(1, Some(full.clone()))
        .unwrap();
    start_disk_file(&mut trial, "1:FULL.DO");
    check_peer(&mut trial, &packet(1, b"X", true), &[6]);
    check_peer(&mut trial, &[4], &[24, 24]);
    assert_eq!(image(&trial, 1), full);
    let mut damaged = original.clone();
    // Change an active chain. A disagreement in free space is allowed.
    let cluster = original[dir_offset(&original, b"DATA  DO") + 10] as usize;
    damaged[96256 + cluster] = 255;
    trial
        .dvi_mut()
        .unwrap()
        .mount(1, Some(damaged.clone()))
        .unwrap();
    xstart(&mut trial, 'r', "1:BAD.DO");
    run(&mut trial, 6_000_000);
    expect_output(&mut trial, &[24, 24]);
    assert_eq!(image(&trial, 1), damaged);
    trial.dvi_mut().unwrap().mount(1, None).unwrap();
    xstart(&mut trial, 's', "1:TEST.BA");
    run(&mut trial, 20_000_000);
    expect_output(&mut trial, &[24, 24]);
    peer(&mut trial, b"\r\nSTILL HERE", &[]);
    assert!(crt(&trial).contains("STILL HERE"), "{}", crt(&trial));
    println!(
        "PASS duplicate name, cancel, malformed BASIC, full disk, FAT disagreement, empty drive"
    );
}
fn big_disk(m: &Machine) {
    let mut trial = m.clone();
    let data: Vec<u8> = (0..33025).map(|i| b'A' + (i % 26) as u8).collect();
    download(&mut trial, "1:BIG.DO", &data);
    upload(&mut trial, "1:BIG.DO", &data);
    assert!(lcd(&trial).contains("Blocks 0259"), "{}", lcd(&trial));
    assert_eq!(word(&trial, 0xfbb6), word(m, 0xfbb6));
    assert_eq!(image(&trial, 0), image(m, 0));
    println!("PASS 33025 bytes across clusters and block number rollover");
}

// Generate reference files with the unmodified Disk BASIC commands.
fn native_upload(mut m: Machine) {
    key(&mut m, 'q');
    command(&mut m, "10 PRINT 6789");
    let program = workspace(&m);
    for line in [
        "SAVE \"1:NAT.BA\"",
        "OPEN \"0:NAT.DO\" FOR OUTPUT AS 1",
        "PRINT#1,\"HELLO\"",
        "CLOSE",
        "SAVEM \"1:NAT.CO\",32768,32799,32768",
    ] {
        disk_line(&mut m, line);
        run(&mut m, 7_000_000);
        assert!(!crt(&m).contains("Error"), "{}", crt(&m));
    }
    let mut co = vec![0, 128, 32, 0, 0, 128];
    co.extend((32768..32800).map(|a| m.peek_memory(a)));
    command(&mut m, "CALL63012");
    connect(&mut m, 's');
    upload(&mut m, "1:NAT.BA", &program);
    upload(&mut m, "0:NAT.DO", b"HELLO\r\n");
    upload(&mut m, "1:NAT.CO", &co);
    println!("PASS upload of independent Disk BASIC SAVE, PRINT# and SAVEM files");
}

// Direct keys must fail even when the user bypasses the visible menu.
fn blocked(m: &Machine, attached: bool) {
    assert!(!lcd(m).contains("ANSI-BBS"));
    assert!(!lcd(m).contains("Install F6"));
    for mode in ['a', 's', 'v', 't'] {
        let mut test = m.clone();
        key(&mut test, mode);
        panel_has(&test, "Q  Back");
        key(&mut test, 'q');
        assert!(lcd(&test).contains("Ok"), "{}", lcd(&test));
        assert_eq!(himem(&test), himem(m));
        assert_eq!(hooks(&test), hooks(m));
    }
    if !attached {
        assert!(lcd(m).contains("DVI required"), "{}", lcd(m));
        let mut boot = m.clone();
        key(&mut boot, 'd');
        panel_has(&boot, "Q  Back");
        assert_eq!(hooks(&boot), hooks(m));
    }
}
fn hardware_attributes(mut m: Machine) {
    enter_crt(&mut m);
    command(&mut m, "E$=CHR$(27)");
    command(&mut m, r#"PRINT E$;"e";"E";E$;"f";"E""#);
    command(&mut m, r#"PRINT E$;"p";"E";E$;"q";"E""#);
    let row = m
        .dvi()
        .unwrap()
        .text()
        .chunks(80)
        .position(|r| r.starts_with(b"EE "))
        .unwrap();
    let raw = history_row(&m, row as u8 + 1);
    assert_eq!(
        raw[81..83].iter().map(|a| a & 3).collect::<Vec<_>>(),
        [0, 1]
    );
    let other = m
        .dvi()
        .unwrap()
        .text()
        .chunks(80)
        .rposition(|r| r.starts_with(b"EE "))
        .unwrap();
    let raw = history_row(&m, other as u8 + 1);
    assert_eq!((raw[81] & 3, raw[82] & 3), (3, 1));
    let mut phases = [false; 2];
    for _ in 0..9 {
        let frame = m.dvi().unwrap().framebuffer();
        let cell = |row: usize, col: usize| {
            let mut data = Vec::new();
            for y in 0..8 {
                let i = (row * 8 + y) * 640 + col * 8;
                data.extend_from_slice(&frame[i..i + 8]);
            }
            data
        };
        let normal = cell(row, 1);
        assert!(normal.contains(&0) && normal.contains(&1));
        assert_eq!(normal, cell(other, 1));
        assert!(normal.iter().zip(cell(other, 0)).all(|(&a, b)| a ^ b == 1));
        let first = cell(row, 0);
        assert!(first == normal || first == [1; 64]);
        phases[usize::from(first == normal)] = true;
        run(&mut m, 400_000);
    }
    assert_eq!(phases, [true; 2]);
    println!("PASS Disk BASIC ESC e/f blink and ESC p/q steady inverse");
}

fn detached_entry(mut m: Machine) {
    let mut unplug = m.clone();
    key(&mut unplug, 'u');
    panel_has(&unplug, "clear variables? Y/N");
    unplug.set_dvi(None);
    key(&mut unplug, 'y');
    run(&mut unplug, 6_000_000);
    assert_eq!(himem(&unplug), 62960);
    panel_has(&unplug, "Select:");

    let mut stale = m.clone();
    stale.set_dvi(None);
    key(&mut stale, 't');
    assert_eq!(himem(&stale), 58263);
    assert_eq!(hooks(&stale), hooks(&m));
    panel_has(&stale, "U  Unload Disk BASIC");
    assert!(!lcd(&stale).contains("Start terminal"));
    key(&mut stale, 'q');
    panel_has(&stale, "Ok");
    connect(&mut m, 'v');
    let mut recording = m.clone();
    let mut dropped = m.clone();
    dropped.set_dvi(None);
    run(&mut dropped, 2_000_000);
    assert!(!lcd(&dropped).contains(&terminal_header()));
    quit_terminal(&mut m);
    let keys = key_table(&m);
    assert_eq!(key_table(&dropped), keys);
    // Disconnect with a live allocation and with a frozen page on screen.
    history_toggle(&mut recording);
    key(&mut recording, '4');
    run(&mut recording, 4_000_000);
    history_allocation(&recording, 4096);
    let mut frozen = recording.clone();
    history_toggle(&mut frozen);
    assert!(lcd(&frozen).contains("F5 Live"));
    for guest in [&mut recording, &mut frozen] {
        guest.set_dvi(None);
        run(guest, 2_000_000);
        assert_eq!(key_table(guest), keys);
        assert!(!lcd(guest).contains(&terminal_header()));
        assert_eq!(guest.peek_memory(0xff43), 0);
    }
    println!("PASS DVI disconnect while recording and viewing history");
    m.set_dvi(None);
    press(&mut m, 7, 5);
    run(&mut m, 2_000_000);
    assert!(!lcd(&m).contains(&terminal_header()));
    assert_eq!(key_table(&m), keys);
    key(&mut m, 'a');
    expect_output(&mut m, b"");
    println!("PASS stale Disk BASIC, disconnected launch and idle disconnect");
}

fn fk(m: &mut Machine, n: u8) {
    press(m, 7, n - 1);
    run(m, 2_000_000);
}

// N used to cancel. It must now leave the prompt and session untouched.
fn check_confirmation(m: &mut Machine) {
    let prompt = lcd(m);
    panel_has(m, "Y Confirm           F8 Cancel");
    assert!(!prompt.contains("N No") && !prompt.contains("F8 Back"));
    key(m, 'n');
    assert_eq!(lcd(m), prompt);
    expect_output(m, b"");
}

fn terminal_header() -> String {
    format!("GTDVI {:>6}", include_str!("../VERSION").trim())
}

fn panel_has(m: &Machine, message: &str) {
    assert!(lcd(m).contains(message), "wanted {message:?} in {}", lcd(m));
}

// Compare actual CRT pixels over several blink phases. A visible block
// inverts all 64 pixels at the logical cursor, even over existing text.
fn cursor_pixels(m: &Machine, visible: bool, label: &str) {
    let mut sample = m.clone();
    let pos = word(m, 0xf639);
    let (col, row) = ((pos >> 8) as usize - 1, (pos & 255) as usize - 1);
    let first = m.dvi().unwrap().framebuffer();
    let mut blink = false;
    for _ in 0..10 {
        run(&mut sample, 220_000);
        let frame = sample.dvi().unwrap().framebuffer();
        if frame == first {
            continue;
        }
        assert!(visible, "{label}: unexpected blink at {pos:04x}");
        let mut changed = 0;
        for (i, (x, y)) in frame.iter().zip(&first).enumerate() {
            if x != y {
                changed += 1;
                assert_eq!(
                    (i % 640 / 8, i / 640 / 8),
                    (col, row),
                    "{label}: misplaced cursor"
                );
            }
        }
        assert_eq!(changed, 64, "{label}");
        blink = true;
    }
    assert_eq!(blink, visible, "{label} at {pos:04x}");
}

fn cursors(mut m: Machine, mode: char) {
    connect(&mut m, mode);
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    input(&mut m, b"\x1b[2J\x1b[2;1H");
    cursor_pixels(&m, true, "start");
    input(&mut m, b"\x1b[?25l");
    cursor_pixels(&m, false, "hide");
    input(
        &mut m,
        b"\x1b[1;1H\x1b[7mGNU nano\x1b[0m\x1b[23;1HHelp\x1b[2;1H\x1b[?25h",
    );
    cursor_pixels(&m, true, "editor redraw");
    input(&mut m, b"abc");
    assert_eq!(word(&m, 0xf639), 0x0402);
    cursor_pixels(&m, true, "typing");
    let mut reset = m.clone();
    input(&mut reset, b"\x1b[?25l\x1bc");
    cursor_pixels(&reset, true, "remote reset");
    input(&mut reset, b"\x1b[?25l");
    fk(&mut reset, 6);
    fk(&mut reset, 4);
    panel_has(&reset, "Reset terminal");
    key(&mut reset, 'y');
    cursor_pixels(&reset, true, "F6 reset");
    input(&mut reset, b"\x1b[?25l");
    fk(&mut reset, 8);
    input(&mut reset, b"BACK");
    expect_cells(&reset, 1, 1, b"BACK");
    fk(&mut reset, 8);
    restart(&mut reset, mode);
    cursor_pixels(&reset, true, "reentry");
    history_toggle(&mut m);
    fk(&mut m, 2);
    run(&mut m, 5_000_000);
    history_allocation(&m, 4096);
    history_stream(&mut m, &b"Row\r\n".repeat(30));
    cursor_pixels(&m, true, "recording");
    for (before, change, after) in [
        (true, false, true),
        (false, false, false),
        (true, true, false),
        (false, true, true),
    ] {
        let mut h = m.clone();
        if !before {
            input(&mut h, b"\x1b[?25l");
        }
        history_toggle(&mut h);
        panel_has(&h, "History frozen");
        cursor_pixels(&h, false, "first frozen page");
        history_key(&mut h, 7, 0);
        cursor_pixels(&h, false, "oldest page");
        if change {
            input(&mut h, if after { b"\x1b[?25h" } else { b"\x1b[?25l" });
        }
        input(&mut h, b"\x1b[5;9H!");
        cursor_pixels(&h, false, "frozen during input");
        history_toggle(&mut h);
        assert_eq!(word(&h, 0xf639), 0x0a05);
        expect_cells(&h, 5, 9, b"!");
        cursor_pixels(&h, after, "live after history");
    }
    println!(
        "PASS {mode} cursor pixels, history, F6 reset, MENU and reentry, bank {}",
        m.rex_bank()
    );
}

fn live_files(mut m: Machine) {
    let before = m.audit_counts();
    let mut reference = m.clone();
    let traffic = (1..=180)
        .map(|i| format!("Line {i:03} abcdefghijklmnopqrstuvwxyz\x1b[6n\r\n"))
        .collect::<String>();
    let mut expected = Vec::new();
    for part in traffic.as_bytes().chunks(800) {
        history_stream(&mut reference, part);
        let mut buf = [0; 256];
        let n = reference.read_serial(&mut buf);
        expected.extend_from_slice(&buf[..n]);
    }
    let mut wire = traffic.as_bytes();
    let mut replies = Vec::new();
    // Refill ahead of a 2400-baud wire. A key takes about 305 bytes.
    // 1..8 are function keys, 9 is Right and 10 types a filename byte.
    for (i, (k, screen)) in [
        (7, "Files RAM:"),
        (9, "NOTE.DO"),
        (1, "Files RAM:"),
        (2, "Files 0:"),
        (3, "Files 1:"),
        (7, "Files 1:"),
        (5, "Send 1:"),
        (8, "Files 1:"),
        (6, "Receive"),
        (4, "Batch to"),
        (8, "Receive"),
        (2, "Default destination"),
        (10, "Default destination"),
        (8, "Receive"),
        (8, "Files 1:"),
        (4, "Send"),
        (6, "Files (comma)"),
        (8, "Send"),
        (8, "Files 1:"),
        (1, "Files RAM:"),
        (6, "Receive"),
        (2, "Default destination"),
    ]
    .into_iter()
    .enumerate()
    {
        let n = if i == 0 { 700 } else { 305 };
        assert_eq!(m.receive_serial(&wire[..n]), n);
        wire = &wire[n..];
        match k {
            9 => press(&mut m, 5, 5),
            10 => {
                key(&mut m, 'u');
            }
            _ => press(&mut m, 7, k - 1),
        }
        if k != 10 {
            run(&mut m, 2_670_000);
        }
        // F8 can still be redrawing after 470k extra cycles while servicing
        // cursor queries. Keep the wire running without refills for up to 500k.
        if k == 8 && screen == "Files 1:" {
            for _ in 0..50 {
                if lcd(&m).contains(screen) {
                    break;
                }
                run(&mut m, 10_000);
            }
        }
        assert!(m.serial_input_pending(), "gap after key {i}");
        panel_has(&m, screen);
        if matches!(screen, "Batch to" | "Default destination" | "Files (comma)") {
            assert_eq!(lcd(&m)[280..].trim_end(), "F8 Back             Esc Close");
        }
        let mut buf = [0; 256];
        let count = m.read_serial(&mut buf);
        assert!(count > 0, "no live replies at {i}");
        replies.extend_from_slice(&buf[..count]);
    }
    assert_eq!(m.receive_serial(wire), wire.len());
    run(&mut m, 12_000_000);
    let mut buf = [0; 2048];
    let n = m.read_serial(&mut buf);
    replies.extend_from_slice(&buf[..n]);
    let after = m.audit_counts();
    assert_eq!(after, (before.0 + traffic.len() as u64, before.1, before.2));
    assert_eq!(expected.iter().filter(|&&x| x == b'R').count(), 180);
    assert_eq!(replies, expected);
    assert_live_screen(&m, &reference);
    // Finish the filename on a clone. Only payload bytes should go
    // to the new file, including XON, XOFF and a cursor request.
    let mut tx = m.clone();
    key(&mut tx, 'u');
    press(&mut tx, 6, 7);
    paced(&mut tx, b"", b"C");
    let payload = b"binary\x11\x13\x1b[6n";
    paced(&mut tx, &packet(1, payload, true), &[6]);
    paced(&mut tx, &[4], &[6]);
    run(&mut tx, 3_000_000);
    file(&tx, b"U     DO", payload);
    assert_live_screen(&tx, &reference);
    input(&mut tx, b"RESUMED");
    input(&mut reference, b"RESUMED");
    assert_live_screen(&tx, &reference);
    local_key(&mut m, '!');
    input(&mut m, b"RESUMED");
    history_allocation(&m, 4096);
    assert_live_screen(&m, &reference);
    history_toggle(&mut m);
    history_toggle(&mut reference);
    history_key(&mut m, 7, 0);
    history_key(&mut reference, 7, 0);
    assert_live_screen(&m, &reference);
    println!(
        "PASS live F7 at {TEST_BAUD} baud, {} bytes, 180 cursor reports, history, bank {}",
        traffic.len(),
        m.rex_bank()
    );
}

fn check_highlight(m: &Machine, slot: usize) {
    for i in 0..200 {
        let byte = m.peek_memory(0xfb44 + (i / 8) as u16);
        let on = byte & (128 >> (i % 8)) != 0;
        assert_eq!(on, i / 10 == slot && i % 10 < 9, "slot {slot} cell {i} {}", lcd(m));
    }
}

// RAM TEXT uses the native document. Stable edits survive a reset.
// Never run the launcher until its full machine-code image has been checked.
fn text_resets(base: &Machine) {
    let area = |m: &Machine| {
        (word(m, 0xfbb0)..word(m, 0xfbb2)).map(|p| m.peek_memory(p)).collect::<Vec<_>>()
    };
    let binaries = area(base);
    let verify = |m: &Machine, expected: &[u8]| {
        check_disk(m);
        assert_eq!(hooks(m), hooks(base));
        assert_eq!(word(m, 0xf5f7), 0xe6e8);
        assert_eq!(area(m), binaries);
        file(m, b"BIN   CO", &bin_data(0));
        file(m, b"FOUR  DO", expected);
        file(m, b"NOTE  DO", b"RAM text\x1a");
        if base.rex_bank() != 0 {
            let start = file_address(base, b"GTDVI   ");
            let size = 6 + word(base, start + 2);
            let launcher: Vec<_> = (start..start + size).map(|p| base.peek_memory(p)).collect();
            file(m, b"GTDVI   ", &launcher);
        }
        for unit in 0..2 {
            assert!(image(m, unit) == image(base, unit));
        }
    };
    let reset = |m: &Machine, expected: &[u8]| {
        let mut n = m.clone();
        n.release_keys();
        n.reset();
        run(&mut n, 18_000_000);
        verify(&n, expected);
        n
    };
    let mut m = base.clone();
    manage(&mut m, 1, 0, "FOUR.DO");
    fk(&mut m, 4);
    run(&mut m, 6_000_000);
    panel_has(&m, "last");
    assert_ne!(word(&m, 0xf5f7), 0xe6e8);
    reset(&m, b"last\x1a");
    disk_type(&mut m, "Added");
    let mut n = reset(&m, b"Addedlast\x1a");
    if base.rex_bank() != 0 {
        command(&mut n, "GTDVI");
        run(&mut n, 5_000_000);
    } else {
        press(&mut n, 6, 7);
        command(&mut n, "CALL63012");
    }
    key(&mut n, 't');
    run(&mut n, 12_000_000);
    panel_has(&n, "F8 Exit");
    upload(&mut n, "RAM:BIN.CO", &bin_data(0));

    // Interrupt the RAM reset handler itself before it restores CHGET.
    let mut again = m.clone();
    let gate = word(&again, 0xf5f7);
    again.reset();
    for _ in 0..1_500_000 {
        run(&mut again, 1);
        if again.registers().pc == gate { break; }
    }
    assert_eq!(again.registers().pc, gate);
    reset(&again, b"Addedlast\x1a");
    fk(&mut m, 7);
    press(&mut m, 5, 5);
    reset(&m, b"Addedlast\x1a");
    fk(&mut m, 6);
    run(&mut m, 4_000_000);
    reset(&m, b"Addedast\x1a");
    press(&mut m, 6, 4);
    run(&mut m, 4_000_000);
    reset(&m, b"Addedlast\x1a");
    fk(&mut m, 8);
    run(&mut m, 5_000_000);
    panel_has(&m, "Files RAM:");
    assert_eq!(area(&m), binaries);
    reset(&m, b"Addedlast\x1a");
    println!("PASS native TEXT warm resets, repeated reset, clipboard, CO integrity and reentry bank {}", base.rex_bank());
}

// Swap just the pointers of two empty records on a clone to reproduce
// older downloads with the clipboard ahead of the last document.
fn unsafe_text_boundary(base: &Machine) {
    let mut m = base.clone();
    download(&mut m, "RAM:EMPTY.DO", b"");
    let doc = file_address(&m, b"EMPTY DO");
    let clip = word(&m, 0xf9a5);
    assert_eq!(doc + 1, clip);
    assert_eq!(clip + 1, word(&m, 0xfbb0));
    assert_eq!([m.peek_memory(doc), m.peek_memory(clip)], [26, 26]);
    let mut ram = m.battery_ram().to_vec();
    let slot = (0xf9ba..0xfa8cu16).step_by(11)
        .find(|&p| word(&m, p + 1) == doc).unwrap();
    for (address, value) in [(slot + 1, clip), (0xf9a5, doc)] {
        let i = (address - 0x8000) as usize;
        ram[i..i+2].copy_from_slice(&value.to_le_bytes());
    }
    assert!(m.restore_battery_ram(&ram));
    let before = m.clone();
    manage(&mut m, 1, 0, "EMPTY.DO");
    fk(&mut m, 4);
    managed_result(&mut m, "Unsafe TEXT boundary");
    for (lo, hi) in [(0x8000, word(&before, 0xfbb6)), (0xf999, 0xfa8c), (0xfbae, 0xfbb8)] {
        assert!((lo..hi).all(|a| m.peek_memory(a) == before.peek_memory(a)));
    }
    assert_eq!(hooks(&m), hooks(&before));
    println!("PASS unsafe legacy TEXT boundary rejected without moving files");
}

// A plausible but shortened primary chain must not free the tail of
// another document. Put its entry in the next sector after deleted slots.
fn guarded_fat(base: &Machine) {
    let mut m = base.clone();
    let other = vec![b'A'; 2600];
    download(&mut m, "0:OTHER.DO", &other);
    let mut original = image(&m, 0).to_vec();
    let entry = dir_offset(&original, b"OTHER DO");
    let first = original[entry + 10] as usize;
    let tail = original[96000 + first] as usize;
    assert!(tail < 80);
    let next = 92160 + 256;
    assert!(entry < next && original[entry + 16] == 255);
    original.copy_within(entry..entry + 16, next);
    original[entry..next].fill(0);
    original[next + 16] = 255;
    let mut trial = m.clone();
    trial.dvi_mut().unwrap().mount(0, Some(original.clone())).unwrap();
    upload(&mut trial, "0:OTHER.DO", &other);

    for fault in ["short", "length", "backup", "reserved", "cycle"] {
        let mut damaged = original.clone();
        match fault {
            "short" => {
                damaged[96000 + first] = 0xc9;
                damaged[96000 + tail] = 255;
            }
            "length" => damaged[96000 + tail] = 0xc1,
            "backup" => damaged[96512 + first] = 0xc9,
            "reserved" => {
                damaged[96512 + 1] = 255;
            }
            "cycle" => {
                // A split elsewhere must not make a shared cycle hang.
                for fat in [96000, 96256, 96512] {
                    damaged[fat + tail] = first as u8;
                }
                damaged[96256 + 79] = 0xc1;
            }
            _ => unreachable!(),
        }
        let mut trial = m.clone();
        trial.dvi_mut().unwrap().mount(0, Some(damaged.clone())).unwrap();
        manage(&mut trial, 2, 0, "NOTE.DO");
        fk(&mut trial, 4);
        managed_result(&mut trial, "disk changed or invalid");
        assert!(image(&trial, 0) == damaged, "{fault}");
    }

    // Unowned entries can differ. Reading must not change the image.
    let mut split = original;
    let free = (0..80).find(|&i| split[96000 + i] == 255).unwrap();
    split[96512 + free] = 0xc1;
    m.dvi_mut().unwrap().mount(0, Some(split.clone())).unwrap();
    upload(&mut m, "0:OTHER.DO", &other);
    assert!(image(&m, 0) == split);
    download(&mut m, "0:NEW.DO", b"new");
    check_fats(&m, 0);
    upload(&mut m, "0:NEW.DO", b"new");
    upload(&mut m, "0:OTHER.DO", &other);
    println!("PASS guarded FAT, second directory sector, reserved space and unowned disagreement");
}

fn check_fats(m: &Machine, unit: usize) {
    let d = image(m, unit);
    assert_eq!(&d[96000..96080], &d[96256..96336]);
    assert_eq!(&d[96000..96080], &d[96512..96592]);
}

fn disk_text(base: &Machine) {
    let intact = |m: &Machine| {
        for (lo, hi) in [(0x8000, word(base, 0xfbb6)), (0xf999, 0xfa8c),
                         (0xfbae, 0xfbb8), (0xfac0, 0xfac2)] {
            assert!((lo..hi).all(|a| m.peek_memory(a) == base.peek_memory(a)));
        }
        assert_eq!(hooks(m), hooks(base));
        assert_eq!(word(m, 0xf5f7), 0xe6e8);
    };
    let mut edit = base.clone();
    manage(&mut edit, 2, 0, "NOTE.DO");
    panel_has(&edit, "F4 Edit");
    fk(&mut edit, 4);
    run(&mut edit, 6_000_000);
    panel_has(&edit, "drive0");
    fk(&mut edit, 7);
    press(&mut edit, 5, 5);
    press(&mut edit, 5, 5);
    fk(&mut edit, 6);
    run(&mut edit, 5_000_000);
    let mut reset = edit.clone();
    reset.reset();
    run(&mut reset, 18_000_000);
    panel_has(&reset, "Select:");
    intact(&reset);
    assert!(image(&reset, 0) == image(base, 0));
    fk(&mut edit, 8);
    run(&mut edit, 5_000_000);
    panel_has(&edit, "Base name (1-6)  0:NOTE");
    intact(&edit);
    let mut discard = edit.clone();
    fk(&mut discard, 8);
    panel_has(&discard, "Discard edits?");
    key(&mut discard, 'y');
    run(&mut discard, 4_000_000);
    panel_has(&discard, "Files 0:");
    assert!(image(&discard, 0) == image(base, 0));
    let mut copy = edit.clone();
    disk_line(&mut copy, "x");
    managed_result(&mut copy, "Saved to 0:NOTEX.DO");
    upload(&mut copy, "0:NOTEX.DO", b"ive0");
    upload(&mut copy, "0:NOTE.DO", b"drive0");
    press(&mut edit, 6, 7);
    run(&mut edit, 2_000_000);
    panel_has(&edit, "Replace original?");
    if base.rex_bank() == 0 {
        // Observe actual metadata writes, without depending on ROM offsets.
        // Reset cloned guests so each checkpoint has the same initial disk.
        let mut writing = edit.clone();
        let dir = dir_offset(image(base, 0), b"NOTE  DO") + 10;
        let metadata = |m: &Machine| {
            let disk = image(m, 0);
            (disk[dir], disk[96000..96768].to_vec())
        };
        let mut last = metadata(&writing);
        let (y, _, _) = FileImport::text_key('y').unwrap();
        writing.set_key(y, true);
        let mut changes = 0;
        for step in 0..6000 {
            run(&mut writing, 5000);
            if step == 30 {
                writing.release_keys();
            }
            let next = metadata(&writing);
            if next == last {
                continue;
            }
            last = next;
            changes += 1;
            let mut interrupted = writing.clone();
            interrupted.release_keys();
            interrupted.reset();
            run(&mut interrupted, 18_000_000);
            panel_has(&interrupted, "Select:");
            intact(&interrupted);
            let disk = image(&interrupted, 0);
            let pos = disk[dir] as usize * 2304;
            assert!(disk[pos..].starts_with(b"drive0\x1a") || disk[pos..].starts_with(b"ive0\x1a"));
            // Restart from MENU and save the surviving version again.
            // Neither reading the split disk nor opening TEXT may repair it.
            let before = disk.to_vec();
            let old = if changes < 4 { "drive0" } else { "ive0" };
            press(&mut interrupted, 6, 7);
            command(&mut interrupted, "CALL63012");
            connect(&mut interrupted, 'v');
            manage(&mut interrupted, 2, 0, "NOTE.DO");
            fk(&mut interrupted, 4);
            run(&mut interrupted, 12_000_000);
            panel_has(&interrupted, old);
            assert!(image(&interrupted, 0) == before);
            key(&mut interrupted, 'z');
            fk(&mut interrupted, 8);
            run(&mut interrupted, 5_000_000);
            press(&mut interrupted, 6, 7);
            run(&mut interrupted, 2_000_000);
            panel_has(&interrupted, "Replace original?");
            key(&mut interrupted, 'y');
            managed_result(&mut interrupted, "Saved to 0:NOTE.DO");
            check_fats(&interrupted, 0);
            upload(&mut interrupted, "0:NOTE.DO", format!("z{old}").as_bytes());
            upload(&mut interrupted, "0:BIN.CO", &bin_data(0));
            if changes == 7 {
                break;
            }
        }
        // Three allocations, directory switch, three releases. A reset
        // between FAT writes may still leave inconsistent table copies.
        assert_eq!(changes, 7);
        let mut protected = edit.clone();
        protected.dvi_mut().unwrap().protect(0);
        key(&mut protected, 'y');
        run(&mut protected, 20_000_000);
        panel_has(&protected, "drive error");
        assert!(image(&protected, 0) == image(base, 0));
        intact(&protected);
        println!("PASS disk TEXT warm reset and resave at seven metadata changes and write protection");
    }
    let mut swapped = edit.clone();
    let mut disk = image(base, 0).to_vec();
    let at = disk[dir_offset(&disk, b"NOTE  DO") + 10] as usize * 2304;
    disk[at] = b'Q';
    swapped.dvi_mut().unwrap().mount(0, Some(disk.clone())).unwrap();
    key(&mut swapped, 'y');
    run(&mut swapped, 15_000_000);
    panel_has(&swapped, "disk changed");
    assert!(image(&swapped, 0) == disk);
    fk(&mut swapped, 8);
    disk_line(&mut swapped, "retry");
    managed_result(&mut swapped, "Saved to 0:RETRY.DO");
    upload(&mut swapped, "0:RETRY.DO", b"ive0");
    key(&mut edit, 'y');
    managed_result(&mut edit, "Saved to 0:NOTE.DO");
    intact(&edit);
    upload(&mut edit, "0:NOTE.DO", b"ive0");
    let mut new = base.clone();
    fk(&mut new, 7);
    fk(&mut new, 3);
    panel_has(&new, "N New");
    key(&mut new, 'n');
    run(&mut new, 4_000_000);
    disk_type(&mut new, "abc");
    fk(&mut new, 8);
    run(&mut new, 4_000_000);
    panel_has(&new, "Save As");
    disk_line(&mut new, "note");
    run(&mut new, 8_000_000);
    panel_has(&new, "File exists");
    fk(&mut new, 8);
    disk_line(&mut new, "new");
    managed_result(&mut new, "Saved to 1:NEW.DO");
    intact(&new);
    upload(&mut new, "1:NEW.DO", b"abc");
    upload(&mut new, "1:NOTE.DO", b"drive1");
    println!("PASS disk TEXT reset, Cut, Save As, discard, swap, retry, replace and New bank {}", base.rex_bank());
}

fn native_text(base: &Machine, basic: &[u8]) {
    // The one-line program is linked at its RAM address on download.
    // REX and a fixed ROM have different amounts of BASIC workspace.
    let program = file_address(base, b"TEST  BA");
    let mut linked = basic.to_vec();
    linked[..2].copy_from_slice(&(program + 12).to_le_bytes());
    file(base, b"TEST  BA", &linked);
    let bytes = |m: &Machine, start: u16, end: u16| {
        (start..end).map(|a| m.peek_memory(a)).collect::<Vec<_>>()
    };
    let free = word(base, 0xfbb6);
    let top = word(base, H_SP);
    let host = host_screen(base);
    let ring = bytes(base, top - 4096, top);
    let mut edit = base.clone();
    manage(&mut edit, 1, 3, "NOTE.DO");
    panel_has(&edit, "F4 Edit");
    fk(&mut edit, 4);
    run(&mut edit, 4_000_000);
    panel_has(&edit, "RAM text");
    assert_eq!(edit.dvi().unwrap().text(), host.0.as_slice());
    let finish = |m: &mut Machine, doc: &[u8], clipboard: &[u8]| {
        fk(m, 8);
        run(m, 4_000_000);
        panel_has(m, "Files RAM:");
        check_highlight(m, 3);
        fk(m, 8);
        panel_has(m, "Files closed");
        assert_eq!(hooks(m), hooks(base));
        assert_eq!(word(m, 0xfb9d), word(base, 0xfb9d));
        assert_eq!(word(m, 0xfbb6), free - 10 + doc.len() as u16 + clipboard.len() as u16);
        for a in [0xfbb0, 0xfbb2, 0xfbb4] {
            assert_eq!(word(m, a), word(base, a) - 10 + doc.len() as u16 + clipboard.len() as u16);
        }
        assert_eq!(word(m, 0xfbae), word(base, 0xfbae));
        let clip = word(m, 0xf9a5);
        assert_eq!(bytes(m, clip, clip + clipboard.len() as u16), clipboard);
        assert_eq!(word(m, 0xf5f7), word(base, 0xf5f7));
        file(m, b"NOTE  DO", doc);
        file(m, b"FOUR  DO", b"last\x1a");
        file(m, b"BIN   CO", &bin_data(0));
        assert_eq!(file_address(m, b"TEST  BA"), program);
        file(m, b"TEST  BA", &linked);
        assert_eq!(host_screen(m), host);
        assert_eq!(key_table(m), key_table(base));
        assert!(bytes(m, top - 4096, top) == ring);
        history_allocation(m, 4096);
        expect_output(m, b"");
        for u in 0..2 {
            assert!(image(m, u) == image(base, u));
        }
    };

    let mut unchanged = edit.clone();
    // Load/Save cannot escape to a different document or device.
    fk(&mut unchanged, 2);
    fk(&mut unchanged, 3);
    press(&mut unchanged, 6, 5);
    run(&mut unchanged, 2_000_000);
    panel_has(&unchanged, "Back");
    assert!(!lcd(&unchanged).contains("Load") && !lcd(&unchanged).contains("Save"));
    finish(&mut unchanged, b"RAM text\x1a", b"\x1a");
    // Opening the first document leaves the clipboard after the last one.
    assert_eq!(file_address(&unchanged, b"FOUR  DO") + 5, word(&unchanged, 0xf9a5));

    let mut grow = edit.clone();
    disk_type(&mut grow, "Added\n");
    finish(&mut grow, b"Added\r\nRAM text\x1a", b"\x1a");
    upload(&mut grow, "RAM:NOTE.DO", b"Added\r\nRAM text");
    manage(&mut grow, 1, 3, "NOTE.DO");
    fk(&mut grow, 4);
    run(&mut grow, 4_000_000);
    panel_has(&grow, "Added");
    fk(&mut grow, 1);
    disk_line(&mut grow, "text");
    finish(&mut grow, b"Added\r\nRAM text\x1a", b"\x1a");

    let mut selected = edit.clone();
    fk(&mut selected, 7);
    for _ in 0..3 {
        press(&mut selected, 5, 5);
    }
    let mut copied = selected.clone();
    fk(&mut copied, 5);
    press(&mut copied, 6, 4);
    run(&mut copied, 3_000_000);
    finish(&mut copied, b"RAMRAM text\x1a", b"RAM\x1a");
    // A download must preserve a nonempty clipboard and insert before it.
    download(&mut copied, "RAM:EMPTY.DO", b"");
    manage(&mut copied, 1, 0, "EMPTY.DO");
    fk(&mut copied, 4);
    run(&mut copied, 4_000_000);
    press(&mut copied, 6, 4);
    run(&mut copied, 3_000_000);
    fk(&mut copied, 8);
    run(&mut copied, 4_000_000);
    panel_has(&copied, "Files RAM:");
    file(&copied, b"EMPTY DO", b"RAM\x1a");
    file(&copied, b"NOTE  DO", b"RAMRAM text\x1a");
    file(&copied, b"FOUR  DO", b"last\x1a");
    file(&copied, b"BIN   CO", &bin_data(0));
    file(&copied, b"TEST  BA", &linked);
    fk(&mut selected, 6);
    let mut cut = selected.clone();
    finish(&mut cut, b" text\x1a", b"RAM\x1a");
    press(&mut selected, 6, 4);
    run(&mut selected, 3_000_000);
    finish(&mut selected, b"RAM text\x1a", b"RAM\x1a");

    for (device, slot, name) in [
        (1, 1, "TEST.BA"),
        (1, 2, "BIN.CO"),
        (2, 1, "BIN.CO"),
        (3, 2, "TEST.BA"),
    ] {
        let mut other = base.clone();
        manage(&mut other, device, slot, name);
        assert!(!lcd(&other).contains("F4 Edit"));
        let menu = lcd(&other);
        fk(&mut other, 4);
        assert_eq!(lcd(&other), menu);
        assert!(bytes(&other, 0x8000, free) == bytes(base, 0x8000, free));
    }

    let mut host_data = edit.clone();
    input(&mut host_data, b"QUEUED");
    assert_eq!(host_data.dvi().unwrap().text(), host.0.as_slice());
    fk(&mut host_data, 8);
    run(&mut host_data, 4_000_000);
    assert!(crt(&host_data).contains("QUEUED"));
    fk(&mut host_data, 8);
    expect_output(&mut host_data, b"");
    file(&host_data, b"NOTE  DO", b"RAM text\x1a");

    if base.rex_bank() == 0 {
        let mut low = base.clone();
        let mut large = vec![b'A'; 10_000];
        download(&mut low, "RAM:BIG.DO", &large);
        let end = word(&low, 0xfbb6);
        manage(&mut low, 1, 0, "BIG.DO");
        fk(&mut low, 4);
        run(&mut low, 10_000_000);
        panel_has(&low, "AAAAA");
        key(&mut low, 'x');
        fk(&mut low, 8);
        run(&mut low, 10_000_000);
        panel_has(&low, "Files RAM:");
        fk(&mut low, 8);
        panel_has(&low, "Files closed");
        assert_eq!(word(&low, 0xfbb6), end + 1);
        large.insert(0, b'x');
        large.push(26);
        file(&low, b"BIG   DO", &large);
        file(&low, b"NOTE  DO", b"RAM text\x1a");
        history_allocation(&low, 4096);
    }
    println!("PASS native TEXT RAM edit, F8, Find, clipboard, neighbours, history and serial at {TEST_BAUD} bank {}",base.rex_bank());
}

fn local_operations(base: &Machine, basic: &[u8]) {
    // An empty drive returns not-ready after a long firmware delay.
    // If this reply is left pending the next directory or CRT command hangs.
    let mut empty = base.clone();
    empty.dvi_mut().unwrap().mount(1, None).unwrap();
    manage(&mut empty, 2, 0, "NOTE.DO");
    fk(&mut empty, 1);
    fk(&mut empty, 3);
    press(&mut empty, 6, 7);
    run(&mut empty, 23_000_000);
    panel_has(&empty, "DVI drive error");
    fk(&mut empty, 8);
    panel_has(&empty, "NOTE.DO");
    fk(&mut empty, 8);
    input(&mut empty, b"AFTER ERROR");
    assert!(crt(&empty).contains("AFTER ERROR"));
    assert!(image(&empty, 0) == image(base, 0));
    expect_output(&mut empty, b"");

    let mut original = base.clone();
    manage(&mut original, 1, 0, "FOUR.DO");
    fk(&mut original, 1);
    fk(&mut original, 3);
    panel_has(&original, "Enter keeps");
    press(&mut original, 6, 7);
    managed_result(&mut original, "Copied to 1:FOUR.DO");
    upload(&mut original, "1:FOUR.DO", b"last");
    let before = word(base, 0xfbb6);
    // Exercise the normal transfer reader as an independent check on
    // header conversion, the text terminator and BASIC link relocation.
    for (src, slot, dst, name, mut bytes) in [
        (1, 3, 1, "NOTE.DO", b"RAM text".to_vec()),
        (1, 2, 2, "BIN.CO", bin_data(0)),
        (2, 1, 2, "BIN.CO", bin_data(0)),
        (3, 1, 1, "BIN.CO", bin_data(1)),
        (2, 2, 1, "TEST.BA", basic.to_vec()),
        (2, 2, 3, "TEST.BA", basic.to_vec()),
    ] {
        let mut m = base.clone();
        manage(&mut m, src, slot, name);
        fk(&mut m, 1);
        fk(&mut m, dst);
        panel_has(&m, "Base name");
        disk_line(&mut m, "NEW");
        let path = format!(
            "{}NEW.{}",
            ["", "RAM:", "0:", "1:"][dst as usize],
            name.split_once('.').unwrap().1
        );
        managed_result(&mut m, &format!("Copied to {path}"));
        if dst == 1 && name.ends_with(".BA") {
            bytes[..2].copy_from_slice(&(word(base, 0xf99a) + 12).to_le_bytes());
        }
        upload(&mut m, &path, &bytes);
        file(&m, b"NOTE  DO", b"RAM text\x1a");
        history_allocation(&m, 4096);
    }
    println!("PASS local RAM, same-drive and cross-device copy, CO headers and BA links");

    for (device, slot, name, len) in [
        (1, 3, "NOTE.DO", 9),
        (1, 2, "BIN.CO", 262),
        (1, 1, "TEST.BA", 14),
        (2, 0, "NOTE.DO", 0),
        (3, 1, "BIN.CO", 0),
    ] {
        let mut m = base.clone();
        manage(&mut m, device, slot, name);
        fk(&mut m, 2);
        disk_line(&mut m, "REDO");
        managed_result(&mut m, "Renamed to");
        let renamed = format!("REDO.{}", name.split_once('.').unwrap().1);
        if device == 1 {
            assert_eq!(word(&m, 0xfbb6), before);
        } else {
            let unit = (device - 2) as usize;
            let mut expected = image(base, unit).to_vec();
            let offset = dir_offset(&expected, if slot == 0 { b"NOTE  DO" } else { b"BIN   CO" });
            expected[offset..offset + 6].copy_from_slice(b"REDO  ");
            assert!(image(&m, unit) == expected);
        }
        manage(&mut m, device, slot, &renamed);
        fk(&mut m, 3);
        panel_has(&m, "Permanently delete?");
        check_confirmation(&mut m);
        for cancel in ['8', '!'] {
            local_key(&mut m, cancel);
            panel_has(&m, "F3 Delete");
            panel_has(&m, &renamed);
            fk(&mut m, 3);
            panel_has(&m, "Permanently delete?");
        }
        key(&mut m, 'y');
        managed_result(&mut m, "Deleted");
        assert_eq!(word(&m, 0xfbb6), before - len);
        file(&m, b"FOUR  DO", b"last\x1a");
        if len != 262 {
            file(&m, b"BIN   CO", &bin_data(0));
        }
        fk(&mut m, 7);
        fk(&mut m, device);
        assert!(!lcd(&m).contains(&renamed) && !lcd(&m).contains(name));
        fk(&mut m, 8);
        history_allocation(&m, 4096);
        assert_eq!(host_screen(&m), host_screen(base));
    }
    println!("PASS local rename and confirmed delete, RAM compaction and directory refresh");

    for fault in [
        "duplicate",
        "rename",
        "protected",
        "shared",
        "incoming",
        "cycle",
    ] {
        let mut m = base.clone();
        let mut disk = image(&m, 0).to_vec();
        let first = disk[dir_offset(&disk, b"NOTE  DO") + 10] as usize;
        let other = dir_offset(&disk, b"BIN   CO") + 10;
        let free = (0..80).find(|i| disk[96000 + i] == 255).unwrap();
        match fault {
            "shared" => disk[other] = first as u8,
            "incoming" | "cycle" => {
                for fat in [96000, 96256, 96512] {
                    disk[fat + free] = first as u8;
                    if fault == "cycle" {
                        disk[fat + first] = free as u8;
                    }
                }
            }
            _ => {}
        }
        m.dvi_mut().unwrap().mount(0, Some(disk.clone())).unwrap();
        if fault == "protected" {
            m.dvi_mut().unwrap().protect(0);
        }
        manage(&mut m, 2, 0, "NOTE.DO");
        let message = match fault {
            "duplicate" => {
                fk(&mut m, 1);
                fk(&mut m, 3);
                press(&mut m, 6, 7);
                "File exists"
            }
            "rename" => {
                fk(&mut m, 2);
                disk_line(&mut m, "NOTE");
                "File exists"
            }
            _ => {
                fk(&mut m, 3);
                key(&mut m, 'y');
                if fault == "protected" {
                    "DVI drive error"
                } else {
                    "DVI disk changed or invalid"
                }
            }
        };
        managed_result(&mut m, message);
        assert!(image(&m, 0) == disk && image(&m, 1) == image(base, 1));
        assert_eq!(word(&m, 0xfbb6), before);
    }
    println!("PASS duplicate name, write protection, shared chain, incoming link and cycle");
}

fn select_file(m: &mut Machine, slot: usize) {
    for _ in 0..slot / 4 {
        press(m, 5, 7);
    }
    for _ in 0..slot % 4 {
        press(m, 5, 5);
    }
}

fn manage(m: &mut Machine, device: u8, slot: u8, name: &str) {
    fk(m, 7);
    fk(m, device);
    select_file(m, slot as usize);
    panel_has(m, "M Manage");
    key(m, 'm');
    panel_has(
        m,
        &format!("Manage {}{name}", ["", "RAM:", "0:", "1:"][device as usize]),
    );
    panel_has(m, "F1 Copy");
    panel_has(m, "F2 Rename");
    panel_has(m, "F3 Delete");
}

fn managed_result(m: &mut Machine, message: &str) {
    for _ in 0..100 {
        run(m, 1_000_000);
        if lcd(m).contains(message) {
            break;
        }
    }
    panel_has(m, message);
    expect_output(m, b"");
    fk(m, 8);
    panel_has(m, "Files ");
    fk(m, 8);
    panel_has(m, "F8 Exit");
    panel_has(m, "Files closed");
    expect_output(m, b"");
}

fn dir_offset(disk: &[u8], name: &[u8; 8]) -> usize {
    (92160..95744)
        .step_by(16)
        .find(|&i| &disk[i..i + 8] == name)
        .unwrap()
}

// Extend the first text file across the 16-bit boundary, skipping every
// allocated cluster (including the directory track). Only fixture disks change.
fn large_local_copy(base: &Machine) {
    let mut m = base.clone();
    let mut source = image(&m, 0).to_vec();
    let offset = dir_offset(&source, b"NOTE  DO");
    let mut chain = vec![source[offset + 10] as usize];
    chain.extend((0..80).filter(|i| source[96000 + i] == 255).take(30));
    assert_eq!(chain.len(), 31);
    let mut data: Vec<_> = (0..70001).map(|i| 32 + (i % 93) as u8).collect();
    data.push(26);
    for (n, part) in data.chunks(2304).enumerate() {
        let start = chain[n] * 2304;
        source[start..start + part.len()].copy_from_slice(part);
        let link = chain
            .get(n + 1)
            .copied()
            .unwrap_or(192 + part.len().div_ceil(256));
        for fat in [96000, 96256, 96512] {
            source[fat + chain[n]] = link as u8;
        }
    }
    m.dvi_mut().unwrap().mount(0, Some(source.clone())).unwrap();
    manage(&mut m, 2, 0, "NOTE.DO");
    fk(&mut m, 1);
    fk(&mut m, 3);
    disk_line(&mut m, "BIG");
    run(&mut m, 16_000_000);
    panel_has(&m, "Esc Cancel");
    let mut cancel = m.clone();
    local_key(&mut cancel, '!');
    managed_result(&mut cancel, "Cancelled");
    assert!(image(&cancel, 0) == source);
    assert!(image(&cancel, 1)[92160..96768] == image(base, 1)[92160..96768]);
    m.receive_serial(b"\x1b[6n");
    for _ in 0..100 {
        run(&mut m, 10_000_000);
        if lcd(&m).contains("Copied to") {
            break;
        }
    }
    let mut reply = [0; 32];
    let n = m.read_serial(&mut reply);
    assert!(reply[..n].starts_with(b"\x1b[") && reply[..n].ends_with(b"R"));
    managed_result(&mut m, "Copied to 1:BIG.DO");
    assert_eq!(word(&m, 0xfbb6), word(base, 0xfbb6));
    assert!(image(&m, 0) == source);
    let disk = image(&m, 1);
    let mut cluster = disk[dir_offset(disk, b"BIG   DO") + 10] as usize;
    for part in data.chunks(2304) {
        assert!(cluster < 80 && cluster != 40 && cluster != 41);
        let start = cluster * 2304;
        assert_eq!(&disk[start..start + part.len()], part);
        cluster = disk[96000 + cluster] as usize;
    }
    assert_eq!(cluster, 192 + (data.len() % 2304).div_ceil(256));
    for fat in [96256, 96512] {
        assert_eq!(&disk[96000..96080], &disk[fat..fat + 80]);
    }
    manage(&mut m, 3, 3, "BIG.DO");
    fk(&mut m, 3);
    key(&mut m, 'y');
    managed_result(&mut m, "Deleted");
    assert_eq!(&image(&m, 1)[96000..96768], &image(base, 1)[96000..96768]);
    println!("PASS 70001-byte local stream, cancel, live serial, release all 31 clusters");
}

fn browser(mut m: Machine) {
    // The ROM must keep flow control enabled until the last prompt.
    let mut flow = m.clone();
    connect_stat(&mut flow, 'v', TEST_BAUD, true);
    flow.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let enabled = flow.peek_memory(0xff42);
    assert_ne!(enabled, 0);
    for n in [7, 6, 2] {
        fk(&mut flow, n);
        assert_eq!(flow.peek_memory(0xff42), enabled);
    }
    let mut closed = flow.clone();
    key(&mut closed, 'u');
    local_key(&mut closed, '!');
    panel_has(&closed, "Live - typing goes to host");
    assert!(!lcd(&closed).contains("Receive RAM:"));
    assert!(!lcd(&closed).contains("Default destination"));
    expect_output(&mut closed, b"");
    key(&mut flow, 'u');
    input(&mut flow, b"PROMPT\x1b[6n");
    expect_output(&mut flow, b"\x1b[1;7R");
    assert_eq!(flow.peek_memory(0xff42), enabled);
    press(&mut flow, 6, 7);
    paced(&mut flow, b"", b"C");
    assert_eq!(flow.peek_memory(0xff42), 0);
    paced(&mut flow, &packet(1, b"\x11\x13", true), &[6]);
    paced(&mut flow, &[4], &[6]);
    run(&mut flow, 3_000_000);
    assert_eq!(flow.peek_memory(0xff42), enabled);
    panel_has(&flow, "8N1E");
    panel_has(&flow, "Live - typing goes to host");
    assert!(!lcd(&flow).contains("Receive RAM:"));
    file(&flow, b"U     DO", b"\x11\x13");
    connect(&mut m, 'v');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    input(&mut m, b"REMOTE");
    let before = host_screen(&m);
    for (n, text) in [
        (6, "Local menu"),
        (1, "TERMINAL MODE"),
        (8, "Local menu"),
        (2, "Save to DVI disk"),
        (1, "Save screen to"),
        (8, "Save to DVI disk"),
        (8, "Local menu"),
        (3, "Printer"),
        (8, "Local menu"),
        (5, "Enable history"),
        (8, "Local menu"),
        (7, "Files RAM:"),
        (8, "Local menu"),
        (1, "TERMINAL MODE"),
        (1, "ANSI-BBS"),
    ] {
        fk(&mut m, n);
        panel_has(&m, text);
    }
    press(&mut m, 6, 7); // Enter applies the staged Mode choice.
    run(&mut m, 2_000_000);
    assert_eq!(host_screen(&m).0[..1920], before.0[..1920]);
    let mut absent = m.clone();
    fk(&mut absent, 7);
    assert!(!lcd(&absent).contains("F5 Send"));
    // Empty and populated grids share the same suffix in ROM. Verify
    // absolute columns and that no stale Send characters survive.
    assert_eq!(&lcd(&absent)[280..320], "F4 Type           F6 Receive  F8 Back   ");
    fk(&mut absent, 3);
    run(&mut absent, 20_000_000);
    panel_has(&absent, "Drive unavailable");
    fk(&mut absent, 1);
    panel_has(&absent, "Files RAM:");
    local_key(&mut absent, '!');
    expect_output(&mut absent, b"");
    let original = image(&m, 0).to_vec();
    m.dvi_mut()
        .unwrap()
        .mount(1, Some(original.clone()))
        .unwrap();
    let basic = vec![13, 128, 10, 0, 0xa3, 32, 49, 50, 51, 52, 53, 0, 0, 0];
    download(&mut m, "RAM:NOTE.DO", b"RAM text");
    // With no following file, TEXT's gap scan must still stop in scratch RAM.
    let mut last = m.clone();
    manage(&mut last, 1, 0, "NOTE.DO");
    fk(&mut last, 4);
    run(&mut last, 4_000_000);
    panel_has(&last, "RAM text");
    key(&mut last, 'x');
    fk(&mut last, 8);
    run(&mut last, 4_000_000);
    panel_has(&last, "Files RAM:");
    fk(&mut last, 8);
    file(&last, b"NOTE  DO", b"xRAM text\x1a");
    assert_eq!(host_screen(&last), host_screen(&m));
    assert_eq!(hooks(&last), hooks(&m));
    download(&mut m, "RAM:BIN.CO", &bin_data(0));
    download(&mut m, "RAM:TEST.BA", &basic);
    download(&mut m, "RAM:FOUR.DO", b"last");
    for unit in [0, 1] {
        download(
            &mut m,
            &format!("{unit}:NOTE.DO"),
            if unit == 0 { b"drive0" } else { b"drive1" },
        );
        download(&mut m, &format!("{unit}:BIN.CO"), &bin_data(unit));
        download(&mut m, &format!("{unit}:TEST.BA"), &basic);
    }
    fk(&mut m, 5);
    fk(&mut m, 2);
    run(&mut m, 5_000_000);
    history_allocation(&m, 4096);
    unsafe_text_boundary(&m);
    text_resets(&m);
    native_text(&m, &basic);
    disk_text(&m);
    if m.rex_bank() == 0 {
        guarded_fat(&m);
    }
    local_operations(&m, &basic);
    large_local_copy(&m);
    live_files(m.clone());
    let crt = host_screen(&m);
    let disks = [image(&m, 0).to_vec(), image(&m, 1).to_vec()];
    fk(&mut m, 7);
    assert_eq!(&lcd(&m)[280..320], "F4 Type  F5 Send  F6 Receive  F8 Back   ");
    panel_has(&m, "FOUR.DO   TEST.BA   BIN.CO    NOTE.DO");
    check_highlight(&m, 0);
    for (row, slot) in [(7, 0), (5, 1), (6, 1), (4, 0)] {
        history_key(&mut m, 5, row);
        check_highlight(&m, slot);
    }
    for (device, data) in [(1, &b"RAM text"[..]), (2, b"drive0"), (3, b"drive1")] {
        fk(&mut m, device);
        for name in ["BIN.CO", "TEST.BA"] {
            panel_has(&m, name);
        }
        let slot = if device == 1 { 3 } else { 0 };
        select_file(&mut m, slot);
        run(&mut m, 1_000_000);
        check_highlight(&m, slot);
        let grid = lcd(&m);
        let mut esc = m.clone();
        fk(&mut esc, 5);
        assert_eq!(lcd(&esc)[280..320].trim_end(), "F8 Back             Esc Close");
        local_key(&mut esc, '!');
        panel_has(&esc, "F8 Exit");
        assert!(!lcd(&esc).contains("F1 ASCII"));
        check_inverse(&esc, 0..0);
        expect_output(&mut esc, b"");
        if device == 3 {
            for proto in [1, 3, 4, 5, 6] {
                let mut send = m.clone();
                fk(&mut send, 5);
                fk(&mut send, proto);
                match proto {
                    1 => {
                        fk(&mut send, 1);
                        paced(&mut send, &[], data);
                    }
                    3 => paced(&mut send, b"C", &large(1, data)),
                    4 => paced(&mut send, b"C", &yhead("NOTE.DO", data.len())),
                    5 => paced(&mut send, &[], &zh(0, 0)),
                    6 => paced(&mut send, &[], &kp(0, b'S', &kparams(1024, true))),
                    _ => unreachable!(),
                }
            }
        }
        let mut back = m.clone();
        press(&mut back, 6, 7);
        run(&mut back, 2_000_000);
        panel_has(&back, "NOTE.DO");
        fk(&mut back, 8);
        assert_eq!(lcd(&back), grid);
        check_highlight(&back, slot);
        expect_output(&mut back, b"");
        let mut tx = m.clone();
        fk(&mut tx, 5);
        panel_has(&tx, "NOTE.DO");
        fk(&mut tx, 2);
        paced(&mut tx, b"C", &packet(1, data, true));
        paced(&mut tx, &[6], &[4]);
        paced(&mut tx, &[6], &[]);
        run(&mut tx, 2_000_000);
        panel_has(&tx, "Transfer complete");
        history_allocation(&tx, 4096);
        assert_eq!(host_screen(&tx), crt);
        for i in [0, 1] {
            assert_eq!(image(&tx, i), disks[i]);
        }
    }
    // Put twenty-six entries beyond a sector of deleted slots to exercise
    // pagination and refresh after a disk change without doing any writes.
    let mut sparse = disks[1].clone();
    let dir = &mut sparse[92160..92160 + 768];
    let mut entry = dir
        .chunks_exact(16)
        .find(|e| &e[..8] == b"NOTE  DO")
        .unwrap()
        .to_vec();
    dir[..256].fill(0);
    dir[256..].fill(255);
    for i in 0..26 {
        entry[3] = b'A' + i as u8;
        dir[256 + i * 16..272 + i * 16].copy_from_slice(&entry);
    }
    let mut swap = m.clone();
    swap.dvi_mut().unwrap().mount(1, Some(sparse)).unwrap();
    fk(&mut swap, 7);
    panel_has(&swap, "NOTA.DO");
    panel_has(&swap, "NOTT.DO");
    check_highlight(&swap, 0);
    // Keyboard matrix rows for Left, Right, Up and Down.
    let (left, right, up, down) = (4, 5, 6, 7);
    let walk = |m: &mut Machine, steps: &[(u8, usize)]| {
        for &(row, slot) in steps {
            history_key(m, 5, row);
            check_highlight(m, slot);
        }
    };
    walk(&mut swap, &[
        (up, 0), (left, 0), (right, 1), (down, 5), (right, 6),
        (down, 10), (left, 9), (up, 5), (up, 1), (right, 2), (right, 3),
    ]);
    // The second page has four files above two. Never select a blank.
    walk(&mut swap, &[
        (right, 0), (down, 4), (right, 5), (right, 5), (down, 5),
        (up, 1), (right, 2), (down, 2), (right, 3), (right, 3),
        (left, 2), (left, 1), (left, 0),
    ]);
    panel_has(&swap, "NOTU.DO");
    walk(&mut swap, &[(left, 3), (down, 7), (right, 4), (left, 7)]);
    panel_has(&swap, "NOTA.DO");
    // Down stops on the bottom row. Right clamps to the final file.
    walk(&mut swap, &[(down, 11), (down, 15), (down, 19), (down, 19), (right, 5)]);
    key(&mut swap, 'm');
    panel_has(&swap, "Manage 1:NOTZ.DO");
    fk(&mut swap, 8);
    check_highlight(&swap, 5);
    swap.dvi_mut().unwrap().mount(1, None).unwrap();
    fk(&mut swap, 7);
    run(&mut swap, 20_000_000);
    panel_has(&swap, "Drive unavailable");
    fk(&mut m, 7);
    fk(&mut m, 6);
    fk(&mut m, 2);
    disk_line(&mut m, "NEW.DO");
    paced(&mut m, b"", b"C");
    paced(&mut m, &packet(1, b"new", true), &[6]);
    paced(&mut m, &[4], &[6]);
    run(&mut m, 3_000_000);
    upload(&mut m, "1:NEW.DO", b"new");
    println!(
        "PASS function keys and file browser at {TEST_BAUD} bank {}",
        m.rex_bank()
    );
}

fn local_key(m: &mut Machine, k: char) {
    match k {
        '6' => press(m, 7, 5),
        '8' => press(m, 7, 7),
        '!' => press(m, 6, 3), // Esc
        _ => return key(m, k),
    }
    run(m, 2_670_000); // same total time as key()
}
fn retained_modes(mut machine: Machine) {
    connect(&mut machine, 'a');
    let m = &mut machine;
    for (k, name) in [
        ('v', "VT100"),
        ('t', "VT52"),
        ('s', "DUMB"),
        ('p', "PETSCII"),
        ('a', "ANSI-BBS"),
    ] {
        for step in ['6', 't', k] {
            local_key(m, step);
        }
        fk(m, 8);
        fk(m, 8);
        assert!(lcd(m).contains(name), "{}", lcd(m));
        match k {
            'v' => peer(m, b"\x1b[c", b"\x1b[?1;0c"),
            't' => peer(m, b"\x1bZ", b"\x1b/Z"),
            's' => {
                peer(m, b"\x1b[6n", b"");
                expect_cells(m, 1, 1, b"[6n");
            }
            'p' => {
                input(m, b"\x93\x0eABC");
                assert_eq!(m.dvi().unwrap().columns(), 40);
                assert_eq!(&history_row(m, 1)[1..4], b"abc");
            }
            _ => {
                input(m, b"\xb2");
                expect_cells(m, 1, 1, b"\x8c");
            }
        }
        history_toggle(m);
        key(m, '4');
        run(m, 6_000_000);
        history_allocation(m, 4096);
        history_toggle(m);
        assert!(lcd(m).contains("F5 Live"));
        history_toggle(m);
        // Release the recording before changing between 40 and 80 columns.
        history_toggle(m);
        key(m, 'd');
        key(m, 'y');
        run(m, 6_000_000);
        println!("PASS {name} retained, decoder and F5 history");
    }
}

fn local_menu(mut m: Machine) {
    connect(&mut m, 'v');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let mut reference = m.clone();
    let traffic = (1..=120)
        .map(|i| format!("Line {i:03} abcdefghijklmnopqrstuvwxyz\x1b[6n\r\n"))
        .collect::<String>();
    history_stream(&mut reference, traffic.as_bytes());
    let mut wire = traffic.as_bytes();
    // Each key takes about 305 character times. Refill well before
    // the wire empties, including when a page is being painted.
    for (i, (k, screen)) in [
        ('6', 1),
        ('t', 2),
        ('8', 1),
        ('!', 0),
        ('6', 1),
        ('x', 1),
        ('t', 2),
        ('!', 0),
        ('6', 1),
        ('t', 2),
        ('8', 1),
        ('t', 2),
        ('8', 1),
        ('8', 0),
    ]
    .into_iter()
    .enumerate()
    {
        let n = if i == 0 { 700 } else { 305 };
        assert_eq!(m.receive_serial(&wire[..n]), n);
        wire = &wire[n..];
        local_key(&mut m, k);
        assert!(m.serial_input_pending(), "gap after key {i}");
        let panel = lcd(&m);
        assert_eq!(
            panel.contains("Local menu"),
            screen == 1,
            "step {i} {panel}"
        );
        assert_eq!(
            panel.contains("F1 ANSI-BBS"),
            screen == 2,
            "step {i} {panel}"
        );
        assert!(!panel.contains("Directory"));
        // DVI-Scroll copies the protected labels before advancing the CRT
        // origin. The last 32 cells wrap into row 1 of the 2 KiB plane.
        // Sample that specific overlap on a clone so key timing is unchanged.
        let page = m.dvi().unwrap().text();
        if page[..32] == page[24 * 80 + 48..25 * 80] {
            let mut settled = m.clone();
            run(&mut settled, 2300);
            expect_cells(&settled, 1, 1, b"Line ");
            expect_cells(&settled, 1, 1, &page[80..160]);
        } else {
            expect_cells(&m, 1, 1, b"Line ");
        }
    }
    assert_eq!(m.receive_serial(wire), wire.len());
    run(&mut m, 12_000_000);
    let mut expected = Vec::new();
    for i in 1..=120 {
        expected.extend(format!("\x1b[{};36R", i.min(24)).bytes());
    }
    for machine in [&mut reference, &mut m] {
        let mut replies = [0; 1024];
        let n = machine.read_serial(&mut replies);
        assert_eq!(&replies[..n], expected.as_slice());
    }
    assert_live_screen(&m, &reference);
    println!(
        "PASS F6 navigation at {TEST_BAUD} baud, {} bytes, 120 cursor replies, bank {}",
        traffic.len(),
        m.rex_bank()
    );

    // Change decoders in the middle of printable traffic. Compare each
    // full page with an uninterrupted connection using the same geometry.
    let mut live = m.clone();
    let mut unchanged = reference.clone();
    for (mode, name) in [
        ('t', "VT52"),
        ('s', "DUMB"),
        ('a', "ANSI-BBS"),
        ('v', "VT100"),
    ] {
        let text = (1..=19)
            .map(|i| format!("{mode}{i:02} {}\r\n", "0123456789".repeat(7)))
            .collect::<String>();
        let mut bytes = text.as_bytes();
        history_stream(&mut unchanged, bytes);
        for (k, n) in [('6', 760), ('t', 305), (mode, 305)] {
            assert_eq!(live.receive_serial(&bytes[..n]), n);
            bytes = &bytes[n..];
            local_key(&mut live, k);
            assert!(live.serial_input_pending());
        }
        assert_eq!(live.receive_serial(bytes), bytes.len());
        run(&mut live, 9_000_000);
        assert!(lcd(&live).contains(name), "{}", lcd(&live));
        assert_eq!(
            &host_screen(&live).0[..1920],
            &host_screen(&unchanged).0[..1920]
        );
        assert_eq!(word(&live, 0xf639), word(&unchanged, 0xf639));
        expect_output(&mut live, b"");
        labels(&live, name);
    }
    println!("PASS switching through all four modes under {TEST_BAUD} baud input");
    // ANSI can reach row 25 with hidden labels. Switching to a DEC
    // mode must clamp the cursor without turning LABEL on or erasing text.
    let mut hidden = m.clone();
    toggle(&mut hidden, "");
    for k in ['6', 't', 'a'] {
        local_key(&mut hidden, k);
    }
    peer(&mut hidden, b"\x1b[25;1HLAST\x1b[6n", b"\x1b[25;5R");
    for k in ['6', 't', 'v'] {
        local_key(&mut hidden, k);
    }
    assert_eq!(hidden.peek_memory(0xf63d), 0);
    expect_cells(&hidden, 25, 1, b"LAST");
    peer(&mut hidden, b"\x1b[6n", b"\x1b[24;5R");
    // Rapid keys may replace a menu that has only partially rendered.
    press(&mut hidden, 7, 5);
    press(&mut hidden, 7, 7);
    run(&mut hidden, 3_000_000);
    assert!(lcd(&hidden)[120..].trim().is_empty(), "{}", lcd(&hidden));
    peer(&mut hidden, b"\x1b[6n", b"\x1b[24;5R");
    let before = host_screen(&m);
    input(&mut m, b"\x1b[");
    for k in ['6', 't', '8', '!'] {
        local_key(&mut m, k);
    }
    assert_eq!(host_screen(&m), before);
    peer(&mut m, b"6n", b"\x1b[24;1R");
    let mut files = m.clone();
    local_key(&mut files, '6');
    key(&mut files, 'f');
    assert!(lcd(&files).contains("Files RAM:"));
    local_key(&mut files, '!');
    assert!(lcd(&files).contains("Cancelled"));
    assert_eq!(host_screen(&files), before);
    local_key(&mut m, '6');
    key(&mut m, 'h');
    assert!(lcd(&m).contains("Enable history"));
    key(&mut m, '4');
    run(&mut m, 4_000_000);
    history_allocation(&m, 4096);
    for (letter, name) in [
        ('t', "VT52"),
        ('s', "DUMB"),
        ('v', "VT100"),
        ('a', "ANSI-BBS"),
    ] {
        let screen = host_screen(&m);
        for k in ['6', 't', letter] {
            local_key(&mut m, k);
        }
        assert!(lcd(&m).contains(name), "{}", lcd(&m));
        assert_eq!(word(&m, 0xf639), screen.1);
        assert_eq!(&host_screen(&m).0[..1920], &screen.0[..1920]);
        labels(&m, name);
        expect_output(&mut m, b"");
        history_allocation(&m, 4096);
        match letter {
            't' => peer(&mut m, b"\x1bZ", b"\x1b/Z"),
            's' => {
                peer(&mut m, b"\x1b[6n", b"");
                expect_cells(&m, 24, 1, b"[6n");
            }
            'v' => peer(&mut m, b"\x1b[6n", b"\x1b[24;4R"),
            _ => peer(&mut m, b"\x1b[6n", b"\x1b[24;4R"),
        }
    }
    history_toggle(&mut m);
    assert!(lcd(&m).contains("F5 Live"));
    history_toggle(&mut m);
    expect_cells(&m, 24, 1, b"[6n");
    local_key(&mut m, '6');
    key(&mut m, 'r');
    panel_has(&m, "Reset terminal");
    check_confirmation(&mut m);
    for cancel in ['8', '!'] {
        let mut keep = m.clone();
        let before = host_screen(&keep);
        history_key(&mut keep, 6, 7);
        panel_has(&keep, "Reset terminal");
        local_key(&mut keep, cancel);
        panel_has(&keep, "Local menu");
        assert_eq!(host_screen(&keep), before);
        expect_output(&mut keep, b"");
    }
    key(&mut m, 'y');
    peer(&mut m, b"\x1b[6n", b"\x1b[1;1R");
    expect_cells(&m, 24, 1, b"   ");
    history_allocation(&m, 4096);
    local_key(&mut m, '6');
    local_key(&mut m, '8');
    assert!(lcd(&m).contains(&terminal_header()));
    restart(&mut m, 'a');
    assert!(lcd(&m).contains("ANSI-BBS"));
    labels(&m, "");
    toggle(&mut m, "ANSI-BBS");
    history_allocation(&m, 0);
    input(&mut m, b"\xb2");
    expect_cells(&m, 1, 1, b"\x8c");
    assert_eq!(history_row(&m, 1)[81] & 3, 3);
    println!("PASS F6 session modes, history, files, reset and ANSI after restart");
}

fn save_prompt(m: &mut Machine, kind: char) {
    local_key(m, '6');
    key(m, 's');
    assert!(lcd(m).contains("Save to DVI disk"), "{}", lcd(m));
    key(m, kind);
}
fn save_name(m: &mut Machine, path: &str, message: &str) {
    disk_line(m, path);
    for _ in 0..120 {
        if lcd(m).contains(message) {
            break;
        }
        run(m, 500_000);
    }
    assert!(lcd(m).contains(message), "{} {:?}", lcd(m), m.registers());
    run(m, 1_000_000);
}
fn save_formats(mut m: Machine) {
    let mut pet = m.clone();
    connect(&mut pet, 'p');
    input(&mut pet, b"\x93\x8e\x60\x61\x62\xa1");
    assert_eq!(&host_screen(&pet).0[..4], b"\xf1\x9e\xf5\xe9");
    save_prompt(&mut pet, 's');
    fk(&mut pet, 1);
    save_name(&mut pet, "0:PET", "Screen saved");
    let saved = String::from("-?|#") + &"\r\n".repeat(25);
    upload(&mut pet, "0:PET.DO", saved.as_bytes());

    connect(&mut m, 'a');
    history_toggle(&mut m);
    fk(&mut m, 2);
    run(&mut m, 6_000_000);
    let graphics = b"  \xda\xc4\xbf\xb3\xdb";
    let mut lines = [graphics.as_slice(), b"  \r\n"].concat().repeat(28);
    lines.extend(b"END");
    history_stream(&mut m, &lines);
    let native = b"  \xf0\xf1\xf2\xf5\xef";
    expect_cells(&m, 1, 1, native);
    let ascii = b"  +-+|#\r\n";
    let screen = host_screen(&m);
    save_prompt(&mut m, 's');
    panel_has(&m, "F1 Format: M100");
    disk_type(&mut m, "0:ART");
    fk(&mut m, 1);
    panel_has(&m, "F1 Format: ASCII");
    assert_eq!(lcd(&m)[200..240].trim(), "0:ART");
    fk(&mut m, 1);
    panel_has(&m, "F1 Format: M100");
    save_name(&mut m, "", "Screen saved");
    let mut raw = [native.as_slice(), b"\r\n"].concat().repeat(24);
    raw.extend(b"END\r\n");
    upload(&mut m, "0:ART.DO", &raw);
    save_prompt(&mut m, 's');
    fk(&mut m, 1);
    save_name(&mut m, "0:ART", "File exists");
    panel_has(&m, "F1 Format: ASCII");
    save_name(&mut m, "2", "Screen saved");
    let mut text = ascii.repeat(24);
    text.extend(b"END\r\n");
    upload(&mut m, "0:ART2.DO", &text);
    save_prompt(&mut m, 'h');
    panel_has(&m, "F1 Format: M100");
    fk(&mut m, 1);
    save_name(&mut m, "0:ALL", "History saved");
    text = ascii.repeat(28);
    text.extend(b"END\r\n");
    upload(&mut m, "0:ALL.DO", &text);
    history_toggle(&mut m);
    history_key(&mut m, 5, 6);
    let page = host_screen(&m);
    fk(&mut m, 7);
    panel_has(&m, "F1 Format: M100");
    fk(&mut m, 1);
    panel_has(&m, "F1 Format: ASCII");
    save_name(&mut m, "0:PAST", "Screen saved");
    assert_eq!(host_screen(&m), page);
    history_toggle(&mut m);
    assert_eq!(host_screen(&m), screen);
    upload(&mut m, "0:PAST.DO", &ascii.repeat(25));
    expect_output(&mut m, b"");
    println!("PASS M100 and ASCII screen, retry, entire history and frozen page");
}

fn save_tests(mut m: Machine) {
    save_formats(m.clone());
    let original = image(&m, 0).to_vec();
    m.dvi_mut()
        .unwrap()
        .mount(1, Some(original.clone()))
        .unwrap();
    connect(&mut m, 'v');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    frozen_page(m.clone());
    input(
        &mut m,
        b"FIRST\r\n   Hello \x1b[7mWORLD\x1b[0m   \x1b[24;77HLAST\x1b[4;9H",
    );
    if m.rex_bank() == 0 {
        let mut m = m.clone();
        input(&mut m, b"\x1b[2J\x1b[H");
        history_toggle(&mut m);
        key(&mut m, '4');
        run(&mut m, 3_000_000);
        let data = (0..28)
            .map(|i| format!("PARTIAL {i:02}\r\n"))
            .collect::<String>()
            + "TAIL";
        history_stream(&mut m, data.as_bytes());
        save_prompt(&mut m, 'h');
        save_name(&mut m, "0:PART", "History saved");
        upload(&mut m, "0:PART.DO", (data + "\r\n").as_bytes());
        save_prompt(&mut m, 's');
        save_name(&mut m, "0:PAGE", "Screen saved");
        let page = (5..28)
            .map(|i| format!("PARTIAL {i:02}\r\n"))
            .collect::<String>()
            + "TAIL\r\n";
        upload(&mut m, "0:PAGE.DO", page.as_bytes());
        println!("PASS partially filled history vs screen");
    }
    let screen = host_screen(&m);
    let mut saved = b"FIRST\r\n   Hello WORLD\r\n".to_vec();
    saved.extend(b"\r\n".repeat(21));
    saved.extend([32; 76]);
    saved.extend(b"LAST\r\n");
    let mut cancel = m.clone();
    save_prompt(&mut cancel, 'h');
    assert!(lcd(&cancel).contains("History off"), "{}", lcd(&cancel));
    let mut enable = cancel.clone();
    local_key(&mut enable, '!');
    fk(&mut enable, 5);
    panel_has(&enable, "Enable history");
    expect_output(&mut enable, b"");
    key(&mut cancel, 's');
    key(&mut cancel, '0');
    local_key(&mut cancel, '8');
    assert!(lcd(&cancel).contains("Save to DVI disk"));
    local_key(&mut cancel, '6');
    panel_has(&cancel, "Save to DVI disk");
    local_key(&mut cancel, '!');
    expect_output(&mut cancel, b"");
    assert_eq!(image(&cancel, 0), original);
    input(&mut m, b"\x1b[");
    save_prompt(&mut m, 's');
    assert!(lcd(&m).contains("Save screen to"), "{}", lcd(&m));
    save_name(&mut m, "0:SCREEN.DO", "Screen saved");
    assert_eq!(screen, host_screen(&m));
    peer(&mut m, b"6n", b"\x1b[4;9R");
    history_allocation(&m, 0);
    assert_eq!(image(&m, 1), original);
    upload(&mut m, "0:SCREEN.DO", &saved);
    println!("PASS screen without history and partial CSI");
    if m.rex_bank() == 0 {
        let mut basic = m.clone();
        quit_terminal(&mut basic);
        press(&mut basic, 6, 7);
        for cmd in [
            "NEW",
            "10 OPEN \"0:SCREEN.DO\" FOR INPUT AS 1",
            "20 INPUT#1,A$",
            "30 CLOSE",
            "40 PRINT A$",
            "CLS",
            "RUN",
        ] {
            disk_line(&mut basic, cmd);
            run(&mut basic, 4_000_000);
        }
        assert!(crt(&basic).contains("FIRST"), "{}", crt(&basic));
        println!("PASS Disk BASIC opens saved screen");
    }
    let existing = image(&m, 0).to_vec();
    save_prompt(&mut m, 's');
    save_name(&mut m, "0:SCREEN", "File exists");
    panel_has(&m, "Enter Save");
    assert_eq!(lcd(&m)[200..240].trim(), "0:SCREEN");
    local_key(&mut m, '!');
    assert_eq!(image(&m, 0), existing);
    expect_output(&mut m, b"");
    if m.rex_bank() == 0 {
        // Both fast length checks and failures after the parser frame
        // was borrowed must keep the keyboard local, even on a retry.
        for (name, error) in [
            ("BA", "Use 0: or 1:"),
            ("BAD", "Invalid name"),
            ("2:BAD", "Invalid name"),
            ("1:BAD.BA", "Invalid name"),
            ("0:SCREEN.DO", "File exists"),
            ("1:TOOLONG.DO", "Use 0: or 1:"),
        ] {
            let mut retry = m.clone();
            save_prompt(&mut retry, 's');
            save_name(&mut retry, name, error);
            panel_has(&retry, "Enter Save");
            assert_eq!(lcd(&retry)[200..240].trim(), name);
            assert_eq!(image(&retry, 0), existing);
            assert_eq!(image(&retry, 1), original);
            for _ in 0..name.len() {
                press(&mut retry, 6, 1);
            }
            disk_type(&mut retry, "1:FIX.DO");
            assert_eq!(lcd(&retry)[200..240].trim(), "1:FIX.DO");
            expect_output(&mut retry, b"");
            save_name(&mut retry, "", "Screen saved");
            panel_has(&retry, "Live - typing goes to host");
            assert!(!lcd(&retry).contains("Enter name"));
            assert_eq!(host_screen(&retry), screen);
            expect_output(&mut retry, b"");
            key(&mut retry, 'x');
            expect_output(&mut retry, b"x");
        }
        println!("PASS Save drafts, local corrections, successful retry and host handoff");
        let mut bad = m.clone();
        save_prompt(&mut bad, 's');
        save_name(&mut bad, "1:BAD.BA", "Invalid name");
        local_key(&mut bad, '!');
        assert_eq!(image(&bad, 1), original);
        let mut full = original.clone();
        for start in [96000, 96256, 96512] {
            for b in &mut full[start..start + 80] {
                if *b == 255 {
                    *b = 0xc1;
                }
            }
        }
        bad.dvi_mut().unwrap().mount(1, Some(full.clone())).unwrap();
        save_prompt(&mut bad, 's');
        save_name(&mut bad, "1:FULL", "Disk or directory full");
        panel_has(&bad, "Enter Save");
        local_key(&mut bad, '!');
        assert_eq!(image(&bad, 1), full);
        bad.dvi_mut().unwrap().mount(1, None).unwrap();
        save_prompt(&mut bad, 's');
        save_name(&mut bad, "1:NONE", "DVI drive error");
        expect_output(&mut bad, b"");
        peer(&mut bad, b"\x1b[6n", b"\x1b[4;9R");
        assert_eq!(host_screen(&bad), screen);
        println!("PASS local save errors leave serial peer and screen untouched");
        let mut last = m.clone();
        for ch in ['6', 't', 'a'] {
            local_key(&mut last, ch);
        }
        toggle(&mut last, "");
        input(&mut last, b"\x1b[2J\x1b[25;1HBottom");
        save_prompt(&mut last, 's');
        save_name(&mut last, "1:LOW", "Screen saved");
        upload(
            &mut last,
            "1:LOW.DO",
            &[b"\r\n".repeat(24), b"Bottom\r\n".to_vec()].concat(),
        );
        println!("PASS 25-row CRT without LABEL");
    }
    input(&mut m, b"\x1b[2J\x1b[H");
    history_toggle(&mut m);
    key(&mut m, '8');
    run(&mut m, 3_000_000);
    let lines = (1..=110)
        .map(|i| format!("Line {i:03} {}\r\n", "0123456789".repeat(6)))
        .collect::<Vec<_>>();
    history_stream(&mut m, lines.concat().as_bytes());
    input(&mut m, b"TAIL");
    let before = host_screen(&m);
    let expected = lines[23..].concat() + "TAIL\r\n";
    if m.rex_bank() == 0 {
        let mut live = m.clone();
        let mut reference = m.clone();
        let traffic = (0..48)
            .map(|i| format!("Incoming {i:03} abcdefghijklmnopqrstuv\x1b[6n\r\n"))
            .collect::<String>();
        let stream = [vec![0; 32], traffic.into_bytes()].concat();
        let bytes = stream.as_slice();
        history_stream(&mut reference, bytes);
        save_prompt(&mut live, 'h');
        disk_type(&mut live, "1:STREAM");
        assert_eq!(live.receive_serial(&bytes[..900]), 900);
        press(&mut live, 6, 7);
        run(&mut live, 5_900_000);
        assert!(live.serial_input_pending());
        assert_eq!(live.receive_serial(&bytes[900..1500]), 600);
        run(&mut live, 6_300_000);
        assert!(live.serial_input_pending());
        assert_eq!(live.receive_serial(&bytes[1500..]), bytes.len() - 1500);
        run(&mut live, 23_000_000);
        assert!(lcd(&live).contains("History saved"), "{}", lcd(&live));
        let mut replies = [0; 512];
        let mut normal = [0; 512];
        let n = live.read_serial(&mut replies);
        let k = reference.read_serial(&mut normal);
        assert_eq!(k, 48 * 8);
        assert_eq!(
            String::from_utf8_lossy(&replies[..n]),
            String::from_utf8_lossy(&normal[..k])
        );
        assert_live_screen(&live, &reference);
        upload(&mut live, "1:STREAM.DO", expected.as_bytes());
        println!(
            "PASS save during {TEST_BAUD} baud stream, {} bytes and 48 replies",
            bytes.len()
        );
    }
    save_prompt(&mut m, 'h');
    assert!(lcd(&m).contains("Save history"), "{}", lcd(&m));
    save_name(&mut m, "1:LOG", "History saved");
    expect_output(&mut m, b"");
    assert_eq!(host_screen(&m), before);
    history_allocation(&m, 8192);
    assert_eq!(image(&m, 0), existing);
    upload(&mut m, "1:LOG.DO", expected.as_bytes());
    history_toggle(&mut m);
    history_key(&mut m, 7, 0);
    run(&mut m, 5_000_000);
    expect_cells(&m, 1, 1, b"Line 024");
    println!(
        "PASS wrapped 8K history to drive 1, {} bytes",
        expected.len()
    );
}

fn large(n: u8, bytes: &[u8]) -> Vec<u8> {
    let mut p = vec![2, n, !n];
    p.extend(bytes);
    p.resize(1027, 26);
    p.extend(zcrc(&p[3..]));
    p
}
fn yhead(name: &str, size: usize) -> Vec<u8> {
    let mut h = if name.is_empty() {
        vec![]
    } else {
        format!("{name}\0{size}").into_bytes()
    };
    h.resize(128, 0);
    packet(0, &h, true)
}
fn paced(m: &mut Machine, send: &[u8], want: &[u8]) {
    let mut got: Vec<u8> = vec![];
    let mut offset = 0;
    for _ in 0..190 {
        if offset < send.len() {
            offset += m.receive_serial(&send[offset..(offset + 32).min(send.len())]);
        }
        run(m, 100_000);
        let mut buf = [0; 256];
        let n = m.read_serial(&mut buf);
        got.extend(&buf[..n]);
        if offset == send.len() && got.len() >= want.len() {
            break;
        }
    }
    assert_eq!(offset, send.len());
    if got != want {
        panic!(
            "sent {:?}, expected {} {:?}, got {} {:?}, first diff {:?}, {}",
            &send[..send.len().min(6)],
            want.len(),
            &want[..want.len().min(20)],
            got.len(),
            &got[..got.len().min(20)],
            got.iter().zip(want).position(|(a, b)| a != b),
            lcd(m)
        );
    }
}
// Exercise the file boundary independently of the packet boundary.
// One complete 1K block on disk, then an empty RAM file in the same batch.
fn stream_edges(mut m: Machine) {
    let mut co = vec![0, 0x90, 0xfa, 3, 0, 0x90];
    co.extend((0..1018).map(|i| i as u8));
    let frame = large(1, &co);
    transfer(&mut m, 'r', "1:ABC123.CO", '1');
    paced(&mut m, &[], b"C");
    paced(&mut m, &frame, &[6]);
    paced(&mut m, &[4], &[6]);
    run(&mut m, 1_000_000);
    transfer(&mut m, 'r', "RAM:ZERO.DO", 'x');
    paced(&mut m, &[], b"C");
    paced(&mut m, &[4], &[6]);
    run(&mut m, 1_000_000);
    transfer(&mut m, 's', "1:ABC123.CO,RAM:ZERO.DO", 'y');
    paced(&mut m, b"C", &yhead("ABC123.CO", 1024));
    paced(&mut m, &[6, 67], &frame);
    paced(&mut m, &[21], &frame);
    paced(&mut m, &[6], &[4]);
    paced(&mut m, &[6, 67], &yhead("ZERO.DO", 0));
    paced(&mut m, &[6, 67], &[4]);
    paced(&mut m, &[6, 67], &yhead("", 0));
    paced(&mut m, &[6], &[]);
    run(&mut m, 1_000_000);
    assert!(lcd(&m).contains("Transfer complete"), "{}", lcd(&m));
    history_allocation(&m, 0);

    // An extra byte beyond the .CO payload is invalid with exact-length
    // framing, even when it looks like legal XMODEM padding.
    let before = image(&m, 0).to_vec();
    press(&mut m, 7, 6);
    run(&mut m, 800_000);
    key(&mut m, 'r');
    key(&mut m, 'y');
    key(&mut m, '0');
    paced(&mut m, &[], b"C");
    paced(&mut m, &yhead("EXTRA.CO", 10), &[6, 67]);
    paced(
        &mut m,
        &packet(1, &[0, 128, 3, 0, 0, 128, 1, 2, 3, 26], true),
        &[6],
    );
    paced(&mut m, &[4], &[24, 24]);
    run(&mut m, 1_000_000);
    assert!(lcd(&m).contains("Invalid"));
    assert_eq!(image(&m, 0), before);
    history_allocation(&m, 0);
    println!(
        "PASS shared stream at {TEST_BAUD} baud, exact 1K replay, empty file and invalid binary tail, bank {}",
        m.rex_bank()
    );
}

fn xy_tests(mut m: Machine) {
    let original = image(&m, 0).to_vec();
    m.dvi_mut().unwrap().mount(1, Some(original)).unwrap();
    connect(&mut m, 'a');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    zbatch(m.clone());
    stream_edges(m.clone());
    let mut z = m.clone();
    input(&mut z, b"\x1b[2J\x1b[Habc**x*");
    expect_cells(&z, 1, 1, b"abc**x*");
    let mut req = zh(0, 0);
    req[19] = 0x8a;
    input(&mut z, &req);
    expect_output(&mut z, &[]);
    assert!(lcd(&z).contains("ZMODEM receive request"), "{}", lcd(&z));
    let mut dismiss = z.clone();
    press(&mut dismiss, 6, 3);
    run(&mut dismiss, 2_000_000);
    assert!(!lcd(&dismiss).contains("receive request"));
    expect_output(&mut dismiss, &[]);
    key(&mut z, 'r');
    expect_output(&mut z, &[]);
    type_line(&mut z, "AUTO.DO");
    paced(&mut z, &[], &zh(1, 0x21000400));
    paced(
        &mut z,
        &[zh(4, 0), zd(b"remote.txt\0\0")].concat(),
        &zh(9, 0),
    );
    paced(&mut z, &[zh(10, 0), zd(b"NEWS")].concat(), &zh(3, 4));
    paced(&mut z, &zh(11, 4), &zh(1, 0x21000400));
    paced(&mut z, &zh(8, 0), &zh(8, 0));
    input(&mut z, b"OO");
    file(&z, b"AUTO  DO", b"NEWS\x1a");
    println!("PASS ZRQINIT prompt, dismissal and confirmed receive");
    let data: Vec<u8> = (0..1101).map(|i| 65 + (i % 26) as u8).collect();
    let p = large(1, &data[..1024]);
    let tail = packet(2, &data[1024..], true);
    let last = large(2, &data[1024..]);
    let mut bad = p.clone();
    bad[860] ^= 1;
    for (dev, dest) in [("RAM:", 'r'), ("0:", '0'), ("1:", '1')] {
        println!("Testing {dev} XMODEM-1K");
        let path = format!("{dev}BIG.DO");
        transfer(&mut m, 'r', &path, if dest == '0' { 'x' } else { '1' });
        paced(&mut m, &[], b"C");
        paced(&mut m, &bad, &[21]);
        paced(&mut m, &p, &[6]);
        paced(&mut m, &p, &[6]);
        paced(&mut m, &tail, &[6]);
        paced(&mut m, &[4], &[6]);
        transfer(&mut m, 's', &path, '1');
        paced(&mut m, b"C", &p);
        paced(&mut m, &[21], &p);
        paced(&mut m, &[6], &last);
        paced(&mut m, &[6], &[4]);
        paced(&mut m, &[6], &[]);
        run(&mut m, 1_000_000);
        let mut binary = m.clone();
        println!("Testing {dev} Y");
        press(&mut m, 7, 6);
        run(&mut m, 800_000);
        key(&mut m, 'r');
        key(&mut m, 'y');
        key(&mut m, dest);
        paced(&mut m, &[], b"C");
        let mut denied = m.clone();
        paced(&mut denied, &yhead("../x.do", 1), &[24, 24]);
        run(&mut denied, 1_000_000);
        assert!(lcd(&denied).contains("Invalid"));
        let mut dup = m.clone();
        paced(&mut dup, &yhead("BIG.DO", 10), &[24, 24]);
        run(&mut dup, 1_000_000);
        assert!(lcd(&dup).contains("File exists"));
        let mut short = m.clone();
        paced(&mut short, &yhead("B.DO", 1101), &[6, 67]);
        paced(&mut short, &p, &[6]);
        paced(&mut short, &[4], &[21]);
        press(&mut short, 6, 3);
        run(&mut short, 1_000_000);
        expect_output(&mut short, &[24, 24]);
        assert_eq!(&key_table(&short)[..30], &key_table(&z)[..30]);
        history_allocation(&short, 0);
        let co = [0, 128, 3, 0, 0, 128, 1, 2, 3];
        let mut ba = [13, 128, 10, 0, 0xa3, 32, 49, 50, 51, 52, 53, 0, 0, 0];
        // Exercise 1K native padding independently of YMODEM's exact sizes.

        for (ext, body) in [("CO", &co[..]), ("BA", &ba[..])] {
            let path = format!("{dev}SMALL.{ext}");
            let start = word(&binary, 0xf99a);
            transfer(&mut binary, 'r', &path, '1');
            paced(&mut binary, &[], b"C");
            paced(&mut binary, &large(1, body), &[6]);
            paced(&mut binary, &[4], &[6]);
            run(&mut binary, 1_000_000);
            let mut expected = body.to_vec();
            if dest == 'r' && ext == "BA" {
                expected[..2].copy_from_slice(&(start + 12).to_le_bytes());
            }
            transfer(&mut binary, 's', &path, '1');
            paced(&mut binary, b"C", &large(1, &expected));
            paced(&mut binary, &[6], &[4]);
            paced(&mut binary, &[6], &[]);
            run(&mut binary, 1_000_000);
            history_allocation(&binary, 0);
        }
        let base = word(&m, 0xf99a);
        for (name, bytes) in [
            ("story.txt", &data[..]),
            ("run.co", &co[..]),
            ("demo.ba", &ba[..]),
        ] {
            let h = yhead(name, bytes.len());
            paced(&mut m, &h, &[6, 67]);
            paced(&mut m, &h, &[6, 67]);
            for (i, b) in bytes.chunks(1024).enumerate() {
                paced(&mut m, &large(i as u8 + 1, b), &[6]);
            }
            paced(&mut m, &[4], &[6, 67]);
        }
        paced(&mut m, &yhead("", 0), &[6]);
        run(&mut m, 1_000_000);
        if dest == 'r' {
            ba[..2].copy_from_slice(&(base + 12).to_le_bytes());
        }
        transfer(
            &mut m,
            's',
            &format!("{dev}STORY.DO,{dev}RUN.CO,{dev}DEMO.BA"),
            'y',
        );
        for (name, bytes) in [
            ("STORY.DO", &data[..]),
            ("RUN.CO", &co[..]),
            ("DEMO.BA", &ba[..]),
        ] {
            paced(&mut m, b"C", &yhead(name, bytes.len()));
            for (i, b) in bytes.chunks(1024).enumerate() {
                paced(
                    &mut m,
                    if i == 0 { &[6, 67] } else { &[6] },
                    &large(i as u8 + 1, b),
                );
            }
            paced(&mut m, &[6], &[4]);
            paced(&mut m, &[21], &[4]);
            paced(&mut m, &[6], &[]);
        }
        paced(&mut m, b"C", &yhead("", 0));
        paced(&mut m, &[6], &[]);
        run(&mut m, 1_000_000);
    }
    // Leave room for classic X and Kermit, below the 1K packet threshold. Fill RAM via the
    // wire so the allocator sees real BASIC arena boundaries.
    for (name, left, limit) in [("PAD1.DO", 2000, 512), ("PAD2.DO", 1300, 256), ("FILL.DO", 850, 94)] {
        let remaining = word(&m, H_SP) - word(&m, 0xfbb6);
        let amount = (remaining - left) as usize;
        transfer(&mut m, 'r', name, 'x');
        paced(&mut m, &[], b"C");
        for (i, b) in vec![65; amount].chunks(128).enumerate() {
            paced(&mut m, &packet(i as u8 + 1, b, true), &[6]);
        }
        paced(&mut m, &[4], &[6]);
        run(&mut m, 2_000_000);
        ktier(m.clone(), limit);
    }
    let free = word(&m, 0xfbb6);
    for protocol in ['1', 'y', 'z'] {
        press(&mut m, 7, 6);
        run(&mut m, 800_000);
        key(&mut m, 'r');
        key(&mut m, protocol);
        assert!(lcd(&m).contains("RAM or directory full"), "{}", lcd(&m));
        expect_output(&mut m, &vec![24; if protocol == 'z' { 8 } else { 2 }]);
        assert_eq!(word(&m, 0xfbb6), free);
        history_allocation(&m, 0);
    }
    // The 232-byte Kermit workspace still fits after 1K protocols refuse.
    let mut small = m.clone();
    kpick(&mut small, 'r');
    let params = b"~* @-#Y1";
    paced(&mut small, &kp(0, b'S', params), &kp(0, b'Y', params));
    paced(&mut small, &kp(1, b'F', b"DROP.DO"), &kp(1, b'Y', &[]));
    paced(&mut small, &kp(2, b'D', b"discard"), &kp(2, b'Y', &[]));
    paced(&mut small, &kp(3, b'Z', b"D"), &kp(3, b'Y', &[]));
    assert_eq!(word(&small, 0xfbb6), free);
    paced(&mut small, &kp(4, b'F', b"ZERO.DO"), &kp(4, b'Y', &[]));
    paced(&mut small, &kp(5, b'Z', &[]), &kp(5, b'Y', &[]));
    paced(&mut small, &kp(6, b'F', b"OK.DO"), &kp(6, b'Y', &[]));
    paced(&mut small, &kp(7, b'D', b"Hi"), &kp(7, b'Y', &[]));
    paced(&mut small, &kp(8, b'Z', &[]), &kp(8, b'Y', &[]));
    paced(&mut small, &kp(9, b'B', &[]), &kp(9, b'Y', &[]));
    run(&mut small, 1_000_000);
    file(&small, b"ZERO  DO", b"\x1a");
    file(&small, b"OK    DO", b"Hi\x1a");
    assert_eq!(word(&small, 0xfbb6), free + 4);
    history_allocation(&small, 0);
    println!(
        "PASS Kermit discard, empty file and low RAM, bank {}",
        small.rex_bank()
    );
    transfer(&mut m, 'r', "TINY.DO", 'x');
    paced(&mut m, &[], b"C");
    paced(&mut m, &packet(1, b"OK", true), &[6]);
    paced(&mut m, &[4], &[6]);
    file(&m, b"TINY  DO", b"OK\x1a");
    println!("PASS {TEST_BAUD} baud XMODEM-1K/YMODEM RAM and DVI 0/1");
}

// Independent short and extended Kermit wire fixtures.
fn kcrc(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &c in data {
        crc ^= c as u16;
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0x8408 } else { 0 };
        }
    }
    crc
}
fn kp3(n: u8, t: u8, data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= 89);
    let mut packet = vec![1, data.len() as u8 + 37, 32 + (n & 63), t];
    packet.extend(data);
    let crc = kcrc(&packet[1..]);
    for shift in [12, 6, 0] {
        packet.push(32 + ((crc >> shift) & 63) as u8);
    }
    packet.push(13);
    packet
}
fn kp(n: u8, t: u8, data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= 91);
    let mut packet = vec![1, data.len() as u8 + 35, 32 + (n & 63), t];
    packet.extend(data);
    let sum = packet[1..].iter().fold(0u8, |a, b| a.wrapping_add(*b));
    packet.push(32 + (sum.wrapping_add(sum >> 6) & 63));
    packet.push(13);
    packet
}
fn kquote(input: &[u8], eighth: bool) -> Vec<u8> {
    let mut out = vec![];
    for &raw in input {
        let mut b = raw;
        if eighth && b >= 128 {
            out.push(b'&');
            b &= 127;
        }
        let low = b & 127;
        if low < 32 || low == 127 {
            out.push(b'#');
            b ^= 64;
        } else if low == b'#' || (eighth && low == b'&') {
            out.push(b'#');
        }
        out.push(b);
    }
    out
}
fn kpick(m: &mut Machine, dest: char) {
    press(m, 7, 6);
    run(m, 800_000);
    key(m, 'r');
    key(m, 'k');
    key(m, dest);
    assert!(lcd(m).contains("Blocks 0000"), "{}", lcd(m));
}
fn kparams(limit: usize, crc: bool) -> Vec<u8> {
    let mut p = b"~* @-#Y1".to_vec();
    if crc {
        p[7] = b'3';
    }
    if limit > 94 {
        p.extend([32, 34, 33, 32 + (limit / 95) as u8, 32 + (limit % 95) as u8]);
    }
    p
}
fn kfold(data: &[u8]) -> u8 {
    let sum = data.iter().fold(0u8, |a, b| a.wrapping_add(*b));
    32 + (sum.wrapping_add(sum >> 6) & 63)
}
fn kdata(seq: u8, data: &[u8], crc: bool) -> Vec<u8> {
    let len = data.len() + if crc { 3 } else { 1 };
    let mut wire = vec![
        1,
        32,
        32 + seq,
        b'D',
        32 + (len / 95) as u8,
        32 + (len % 95) as u8,
    ];
    wire.push(kfold(&wire[1..]));
    wire.extend(data);
    if crc {
        let check = kcrc(&wire[1..]);
        for shift in [12, 6, 0] {
            wire.push(32 + ((check >> shift) & 63) as u8);
        }
    } else {
        wire.push(kfold(&wire[1..]));
    }
    wire.push(13);
    wire
}
fn ktier(mut m: Machine, limit: usize) {
    let free = word(&m, 0xfbb6);
    kpick(&mut m, 'r');
    if limit < 1024 && m.rex_bank() == 0 && env::var_os("TERM_KERMIT").is_some() {
        let mut live = m.clone();
        let dir = format!("tier{limit}");
        fs::create_dir(&dir).unwrap();
        let mut text = vec![b'L'; limit + 8];
        fs::write(format!("{dir}/TESTL.DO"), &text).unwrap();
        let mut cmd = std::process::Command::new("python3");
        cmd.current_dir(&dir).args(["../kermit_peer.py", "-s", "TESTL.DO"]);
        pump(&mut live, cmd, 'r', false, true);
        text.push(26);
        file(&live, b"TESTL DO", &text);
    }
    let init = kp(0, b'S', &kparams(4096, true));
    let ack = kp(0, b'Y', &kparams(limit, true));
    paced(&mut m, &init, &ack);
    paced(&mut m, &init, &ack);
    paced(&mut m, &kp3(1, b'F', b"TIER.DO"), &kp3(1, b'Y', &[]));
    let mut text = vec![b'T'; if limit == 94 { 89 } else { limit - 3 }];
    let packet = if limit == 94 {
        kp3(2, b'D', &text)
    } else {
        kdata(2, &text, true)
    };
    paced(&mut m, &packet, &kp3(2, b'Y', &[]));
    paced(&mut m, &kp3(3, b'Z', &[]), &kp3(3, b'Y', &[]));
    paced(&mut m, &kp3(4, b'B', &[]), &kp3(4, b'Y', &[]));
    run(&mut m, 1_000_000);
    text.push(26);
    file(&m, b"TIER  DO", &text);
    assert_eq!(word(&m, 0xfbb6), free + text.len() as u16);
    history_allocation(&m, 0);
    println!(
        "PASS Kermit automatic receive limit {limit} bank {}",
        m.rex_bank()
    );
}
fn klong(base: &Machine) {
    ktier(base.clone(), 1024);
    for crc in [true, false] {
        let mut m = base.clone();
        let short = if crc { kp3 } else { kp };
        let init = kp(0, b'S', &kparams(512, crc));
        kpick(&mut m, '0');
        paced(&mut m, &init, &kp(0, b'Y', &kparams(1024, crc)));
        paced(&mut m, &short(1, b'F', b"LONG.DO"), &short(1, b'Y', &[]));
        let text = vec![b'K'; 1024 - if crc { 3 } else { 1 }];
        let packet = kdata(2, &text, crc);
        let nack = short(2, b'N', &[]);
        let mut corrupt = packet.clone();
        corrupt[6] ^= 1;
        paced(&mut m, &corrupt, &nack);
        let mut oversized = text.clone();
        oversized.push(b'X');
        paced(&mut m, &kdata(2, &oversized, crc), &nack);
        let mut corrupt = packet.clone();
        corrupt[600] ^= 1;
        paced(&mut m, &corrupt, &nack);
        assert_eq!(image(base, 0), image(&m, 0));
        paced(&mut m, &packet, &short(2, b'Y', &[]));
        paced(&mut m, &packet, &short(2, b'Y', &[]));
        paced(&mut m, &short(3, b'Z', &[]), &short(3, b'Y', &[]));
        paced(&mut m, &short(4, b'B', &[]), &short(4, b'Y', &[]));
        run(&mut m, 1_000_000);
        transfer(&mut m, 's', "0:LONG.DO", 'k');
        paced(&mut m, &[], &kp(0, b'S', &kparams(1024, true)));
        // The continuation flag shifts WINDO and MAXLX1/MAXLX2 one field.
        let mut params = kparams(512, crc);
        params[9] |= 1;
        params.insert(10, 32);
        paced(&mut m, &kp(0, b'Y', &params), &short(1, b'F', b"LONG.DO"));
        let mut n = 1;
        for chunk in text.chunks(512 - if crc { 5 } else { 3 }) {
            let next = if chunk.len() < 90 {
                short(n + 1, b'D', chunk)
            } else {
                kdata(n + 1, chunk, crc)
            };
            paced(&mut m, &short(n, b'Y', &[]), &next);
            n += 1;
            paced(&mut m, &short(n, b'N', &[]), &next);
        }
        paced(&mut m, &short(n, b'Y', &[]), &short(n + 1, b'Z', &[]));
        paced(&mut m, &short(n + 1, b'Y', &[]), &short(n + 2, b'B', &[]));
        input(&mut m, &short(n + 2, b'Y', &[]));
        assert!(lcd(&m).contains("Transfer complete"));
        println!("PASS Kermit long CRC={crc} header, oversize, payload, duplicate and disk replay bank {}",m.rex_bank());
    }
}

fn ktests(mut m: Machine) {
    let copy = image(&m, 0).to_vec();
    m.dvi_mut().unwrap().mount(1, Some(copy)).unwrap();
    connect(&mut m, 'a');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    klong(&m);
    if std::env::var_os("TERM_KERMIT").is_some() && m.rex_bank() == 0 {
        klive(m.clone());
    }
    let init = b"~* @-#Y1";
    assert_eq!(kcrc(b"123456789"), 0x2189);
    let offer = b"~* @-#Y3";
    let text = b"ABC#&\r\n\x7f\x80\xf1";
    let co = [0, 144, 6, 0, 0, 144, 0, 13, 35, 38, 128, 255];
    let fresh = m.clone();
    for crc in [false, true] {
        m = fresh.clone();
        let packet = if crc { kp3 } else { kp };
        for (dev, dest) in [("RAM:", 'r'), ("0:", '0'), ("1:", '1')] {
            let mut ba = [13, 128, 10, 0, 0xa3, 32, 49, 50, 51, 52, 53, 0, 0, 0];
            let base = word(&m, 0xf99a);
            let use8 = dest != '0';
            let parms = match (crc, use8) {
                (true, true) => b"~* @-#&3",
                (false, true) => b"~* @-#&1",
                (true, false) => offer,
                (false, false) => init,
            };
            kpick(&mut m, dest);
            paced(&mut m, &kp(0, b'S', parms), &kp(0, b'Y', parms));
            paced(&mut m, &kp(0, b'S', parms), &kp(0, b'Y', parms));
            let mut cancel = m.clone();
            paced(
                &mut cancel,
                &packet(1, b'F', b"PART.DO"),
                &packet(1, b'Y', &[]),
            );
            paced(
                &mut cancel,
                &packet(2, b'D', b"skip"),
                &packet(2, b'Y', &[]),
            );
            press(&mut cancel, 6, 3);
            run(&mut cancel, 1_000_000);
            expect_output(&mut cancel, &packet(3, b'E', b"X"));
            assert!(lcd(&cancel).contains("Cancelled"));
            assert_eq!(word(&cancel, 0xfbb6), word(&m, 0xfbb6));
            for d in [0, 1] {
                assert_eq!(image(&cancel, d), image(&m, d));
            }
            history_allocation(&cancel, 0);
            let mut unsafe_name = m.clone();
            paced(
                &mut unsafe_name,
                &packet(1, b'F', b"../A.DO"),
                &packet(1, b'E', b"X"),
            );
            let mut seq = 1;
            for (name, data) in [
                ("info.txt", &text[..]),
                ("code.co", &co[..]),
                ("test.ba", &ba[..]),
            ] {
                paced(
                    &mut m,
                    &packet(seq, b'F', name.as_bytes()),
                    &packet(seq, b'Y', &[]),
                );
                seq += 1;
                let p = packet(seq, b'D', &kquote(data, use8));
                let mut bad = p.clone();
                if crc && name == "info.txt" {
                    // A valid Type 1 data packet cannot renegotiate the check.
                    paced(&mut m, &kp(seq, b'D', b"legacy"), &packet(seq, b'N', &[]));
                    // Reordering leaves the type-1 sum unchanged.
                    bad.swap(4, 5);
                    paced(&mut m, &bad, &packet(seq, b'N', &[]));
                    bad = p.clone();
                    for offset in 2..=4 {
                        let mut damaged = p.clone();
                        damaged[p.len() - offset] ^= 1;
                        paced(&mut m, &damaged, &packet(seq, b'N', &[]));
                    }
                }
                bad[4] ^= 1;
                paced(&mut m, &bad, &packet(seq, b'N', &[]));
                paced(&mut m, &p, &packet(seq, b'Y', &[]));
                paced(&mut m, &p, &packet(seq, b'Y', &[]));
                seq += 1;
                paced(&mut m, &packet(seq, b'Z', &[]), &packet(seq, b'Y', &[]));
                paced(&mut m, &packet(seq, b'Z', &[]), &packet(seq, b'Y', &[]));
                seq += 1;
            }
            paced(&mut m, &packet(seq, b'B', &[]), &packet(seq, b'Y', &[]));
            run(&mut m, 1_000_000);
            assert!(lcd(&m).contains("Transfer complete"), "{}", lcd(&m));
            if dest == 'r' {
                ba[..2].copy_from_slice(&(base + 12).to_le_bytes());
            }
            transfer(
                &mut m,
                's',
                &format!("{dev}INFO.DO,{dev}CODE.CO,{dev}TEST.BA"),
                'k',
            );
            paced(&mut m, &[], &kp(0, b'S', &kparams(1024, true)));
            if crc {
                // A peer advertising LEN=13 allows eight quoted bytes with CRC.
                let mut tiny = m.clone();
                paced(
                    &mut tiny,
                    &kp(0, b'Y', b"-* @-#Y3"),
                    &kp3(1, b'F', b"INFO.DO"),
                );
                paced(&mut tiny, &kp3(1, b'Y', &[]), &kp3(2, b'D', b"ABC##&"));
                let mut legacy = m.clone();
                paced(&mut legacy, &kp(0, b'Y', &[]), &kp(1, b'F', b"INFO.DO"));
            }
            let mut ack = kp(0, b'Y', parms);
            let mut seq = 1;
            for (name, data) in [
                ("INFO.DO", &text[..]),
                ("CODE.CO", &co[..]),
                ("TEST.BA", &ba[..]),
            ] {
                paced(&mut m, &ack, &packet(seq, b'F', name.as_bytes()));
                seq += 1;
                let pkt = packet(seq, b'D', &kquote(data, use8));
                paced(&mut m, &packet(seq - 1, b'Y', &[]), &pkt);
                paced(&mut m, &packet(seq, b'N', &[]), &pkt);
                paced(&mut m, &packet(seq, b'Y', &[]), &packet(seq + 1, b'Z', &[]));
                seq += 1;
                ack = packet(seq, b'Y', &[]);
                seq += 1;
            }
            paced(&mut m, &ack, &packet(seq, b'B', &[]));
            input(&mut m, &packet(seq, b'Y', &[]));
            assert!(lcd(&m).contains("Transfer complete"), "{}", lcd(&m));
            history_allocation(&m, 0);
            let mut conflict = m.clone();
            kpick(&mut conflict, dest);
            paced(&mut conflict, &kp(0, b'S', &[]), &kp(0, b'Y', b"~* @-#N1"));
            paced(&mut conflict, &kp(1, b'F', b"INFO.DO"), &kp(1, b'E', b"X"));
            run(&mut conflict, 1_000_000);
            assert!(lcd(&conflict).contains("File exists"));
            println!(
                "PASS {TEST_BAUD} Kermit {dev} CRC={crc} DO CO BA batch, quoting and retries, bank {}",
                m.rex_bank()
            );
        }
    }
    // A single batch can read all three devices. Retry an identical header
    // and negotiate a smaller LEN before sending the native byte streams.
    transfer(&mut m, 's', "RAM:INFO.DO,0:INFO.DO,1:INFO.DO", 'k');
    paced(&mut m, &[], &kp(0, b'S', &kparams(1024, true)));
    let mut ack = kp(0, b'Y', b"4* @-#Y1");
    for seq in [1, 4, 7] {
        let hdr = kp(seq, b'F', b"INFO.DO");
        paced(&mut m, &ack, &hdr);
        paced(&mut m, &kp(seq, b'N', &[]), &hdr);
        paced(
            &mut m,
            &kp(seq, b'Y', &[]),
            &kp(seq + 1, b'D', &kquote(text, false)),
        );
        paced(&mut m, &kp(seq + 1, b'Y', &[]), &kp(seq + 2, b'Z', &[]));
        ack = kp(seq + 2, b'Y', &[]);
    }
    paced(&mut m, &ack, &kp(10, b'B', &[]));
    input(&mut m, &kp(10, b'Y', &[]));
    assert!(lcd(&m).contains("Transfer complete"));
    println!("PASS Kermit mixed-device batch and header retry");
}

fn klive(mut m: Machine) {
    use std::process::Command;
    let txt = b"Kermit # & ~ test\r\n".repeat(335);
    let mut co = vec![0, 144, 0, 1, 0, 144];
    co.extend(0..=255u8);
    fs::create_dir("ksrc").unwrap();
    fs::create_dir("kdst").unwrap();
    fs::write("ksrc/NEWS.DO", &txt).unwrap();
    fs::write("ksrc/BIN.CO", &co).unwrap();
    for dir in ['r', 's'] {
        let mut cmd = Command::new("python3");
        cmd.arg("../kermit_peer.py");
        if dir == 'r' {
            kpick(&mut m, '1');
            cmd.current_dir("ksrc").args(["-s", "NEWS.DO", "BIN.CO"]);
        } else {
            transfer(&mut m, 's', "1:NEWS.DO,1:BIN.CO", 'k');
            cmd.current_dir("kdst").arg("-r");
        }
        pump(&mut m, cmd, dir, false, true);
    }
    for (name, body) in [("NEWS.DO", txt), ("BIN.CO", co)] {
        let other = fs::read(format!("kdst/{name}"))
            .or_else(|_| fs::read(format!("kdst/{}", name.to_lowercase())))
            .unwrap();
        assert_eq!(other.len(), body.len());
        assert_eq!(other, body);
    }
    println!("PASS C-Kermit live {TEST_BAUD} baud, long packets, text and binary 00..FF");
}

#[cfg(feature = "audit")]
mod audit;

mod startup;

fn launcher_files(mut m: Machine) {
    key(&mut m, 'q');
    command(&mut m, "10 PRINT 12345");
    disk_line(&mut m, r#"SAVE "TEST.BA""#);
    disk_line(&mut m, r#"OPEN "KEEP.DO" FOR OUTPUT AS 1"#);
    disk_line(&mut m, r#"PRINT #1,"KEEP""#);
    command(&mut m, "CLOSE");
    disk_line(&mut m, r#"SAVEM "TEST.CO",32768,32799,32768"#);
    let start = word(&m, 0xfbb2);
    let files = |m: &Machine| (0x8001..start).map(|i| m.peek_memory(i)).collect::<Vec<_>>();
    let before = files(&m);
    file(&m, b"KEEP  DO", b"KEEP\r\n\x1a");

    let mut collision = m.clone();
    disk_line(&mut collision, r#"SAVEM "GTDVI.CO",32768,32799,32768"#);
    command(&mut collision, "CALL63012");
    assert!(!lcd(&collision).contains("Add GTDVI to MENU"));
    let end = word(&collision, 0xfbb2);
    key(&mut collision, 'l');
    assert_eq!(word(&collision, 0xfbb2), end);

    command(&mut m, "CALL63012");
    key(&mut m, 'l');
    run(&mut m, 6_000_000);
    assert!(lcd(&m).contains("GTDVI "));
    assert_eq!(files(&m), before);
    command(&mut m, "GTDVI");
    run(&mut m, 6_000_000);
    assert!(lcd(&m).contains("DVI required"));
    key(&mut m, 'q');
    run(&mut m, 5_000_000);
    assert!(lcd(&m).contains("Select:"));
    println!("PASS fixed launcher, existing RAM files, name conflict and MENU return");
}

mod transfer_math;

fn main() {
    // POLL_SERIAL mirrors this US ROM queue/flow predicate.
    let args: Vec<_> = env::args().collect();
    let firmware = Path::new(&args[2]);
    let system = fs::read(&args[1]).unwrap();
    assert_eq!(&system[0x363..0x365], &[0xfb, 0xc9]);
    assert_eq!(&system[0x6d6d..0x6d7e], &[0x3a, 0x42, 0xff, 0xb7, 0xca, 0x79, 0x6d,
        0x3a, 0x41, 0xff, 0x3c, 0xc8, 0x3a, 0x86, 0xff, 0xb7, 0xc9]);
    // Direct reads implement the US ROM's BREAK and ring semantics.
    // The emulator counts both paths at their DCR M.
    assert_eq!(&system[0x6d88..0x6d8c], &[0xcd, 0x9f, 0x72, 0xd8]);
    assert_eq!(&system[0x6d97..0x6d9d], &[0xf3, 0x35, 0xcd, 0xfc, 0x6d, 0x7e]);
    assert_eq!(&system[0x6dfc..0x6e0b], &[0x23, 0x4e, 0x79, 0x3c, 0xe6, 0x3f, 0x77,
        0xeb, 0x21, 0x46, 0xff, 0x06, 0x00, 0x09, 0xc9]);
    let rom = RomImage::system(system).unwrap();
    let mut machine = Machine::new(
        MachineConfig {
            ram_size: RamSize::KiB32,
        },
        rom,
    );
    let mut fixed = machine.clone();
    fixed.set_option_rom(Some(
        RomImage::new(fs::read("switcher.rom").unwrap()).unwrap(),
    ));
    if cfg!(feature = "audit") {
        #[cfg(feature = "audit")]
        audit::start(fixed, firmware);
        return;
    }
    if args.get(3).map(String::as_str) == Some("--readback-only") {
        readback_faults(fixed, firmware);
        return;
    }
    transfer_math::check(&fs::read("switcher.rom").unwrap());
    if env::var_os("CLIP_PROBE").is_some() {
        boot_dvi(&mut fixed, firmware);
        press(&mut fixed, 6, 7);
        command(&mut fixed, "CALL63012");
        connect_stat(&mut fixed, 'v', 9600, false);
        let m = &mut fixed;
        m.set_serial_line(Some(
            model100_core::SerialLineSettings::new(9600, 8, model100_core::SerialParity::None, 1)
                .unwrap(),
        ));
        download(m, "RAM:NOTE.DO", b"RAM text");
        manage(m, 1, 0, "NOTE.DO");
        fk(m, 4);
        run(m, 4_000_000);
        panel_has(m, "RAM text");
        fk(m, 7);
        for _ in 0..3 {
            press(m, 5, 5);
        }
        fk(m, 5);
        println!("TEXT f650={:02x}", m.peek_memory(0xf650));
        press(m, 6, 4);
        run(m, 3_000_000);
        fk(m, 8);
        run(m, 4_000_000);
        panel_has(m, "Files RAM:");
        fk(m, 8);
        run(m, 4_000_000);
        file(m, b"NOTE  DO", b"RAMRAM text\x1a");
        let clip = word(m, 0xf9a5);
        assert_eq!(
            (0..4).map(|n| m.peek_memory(clip + n)).collect::<Vec<_>>(),
            b"RAM\x1a"
        );
        println!(
            "PASS TEXT copied and pasted RAM. Terminal f650={:02x}",
            m.peek_memory(0xf650)
        );
        expect_output(m, b"");
        for _ in 0..2 {
            press(m, 6, 4);
            run(m, 3_000_000);
            let mut buf = [0; 128];
            let n = m.read_serial(&mut buf);
            assert_eq!(&buf[..n], b"RAM");
            println!(
                "PASTE terminal {:02x?} mode={}",
                &buf[..n],
                lcd(m).contains("VT52")
            );
        }
        assert!(!lcd(m).contains("VT52"));
        let mut v = m.clone();
        grph(&mut v);
        panel_has(&v, "VT52");
        expect_output(&mut v, b"");
        grph(&mut v);
        panel_has(&v, "VT100");
        expect_output(&mut v, b"");
        press(&mut v, 8, 2);
        panel_has(&v, "VT100");
        expect_output(&mut v, b"");
        println!("PASS single GRPH and Ctrl+GRPH");
        return;
    }
    if env::var_os("DIAL_PROBE").is_some() {
        startup::direct_menu(fixed.clone(), firmware);
        boot_dvi(&mut fixed, firmware);
        press(&mut fixed, 6, 7);
        command(&mut fixed, "CALL63012");
        address_book(fixed.clone());
        retained_modes(fixed.clone());
        return;
    }
    if env::var_os("VARIANT_PROBE").is_some() {
        boot_dvi(&mut fixed, firmware);
        press(&mut fixed, 6, 7);
        command(&mut fixed, "CALL63012");
        variant_stream(fixed.clone());
        variants(fixed.clone());
        pet_grph(fixed.clone());
        petscii(fixed.clone());
        return;
    }
    if let Ok(mode) = env::var("GTDVI_Z_PROBE") {
        assert_eq!(TEST_BAUD, 2400, "Run without --paced flags");
        boot_dvi(&mut fixed, firmware);
        check_disk(&fixed);
        press(&mut fixed, 6, 7);
        command(&mut fixed, "CALL63012");
        connect_stat(&mut fixed, 's', 9600, false);
        if mode == "rts" {
            for k in [6, 1, 5, 5] {
                fk(&mut fixed, k);
            }
            panel_has(&fixed, "F5 Flow RTS/CTS");
            press(&mut fixed, 6, 7);
            run(&mut fixed, 3_000_000);
            panel_has(&fixed, "8N1H");
        }
        let copy = image(&fixed, 0).to_vec();
        fixed.dvi_mut().unwrap().mount(1, Some(copy)).unwrap();
        fixed.set_serial_line(Some(
            model100_core::SerialLineSettings::new(9600, 8, model100_core::SerialParity::None, 1)
                .unwrap(),
        ));
        let (path, len) = match mode.as_str() {
            "ram" => ("RAM:BIG.DO", 20480),
            "binary" => ("RAM:BIG.CO", 20480),
            "window" | "rts" => ("1:BIG.DO", 70001),
            "raw" => ("1:BIG.DO", 4097),
            _ => panic!("Expected ram, binary, window, rts or raw"),
        };
        let data = if mode == "binary" {
            let mut file = vec![0u8, 144, len as u8, (len >> 8) as u8, 0, 144];
            file.extend((0..len).map(|i| i as u8));
            file
        } else {
            (0..len).map(|i| 32 + (i % 95) as u8).collect()
        };
        let (_, lost, full) = fixed.audit_counts();
        live(&mut fixed, path, &data);
        let (_, after_lost, after_full) = fixed.audit_counts();
        assert_eq!((after_lost, after_full), (lost, full));
        if mode == "rts" {
            assert!(!fixed.rts_paused());
        }
        println!("PASS {mode} at 9600, {} bytes, no receive losses", data.len());
        return;
    }
    let mut plain = fixed.clone();
    run(&mut plain, 12_000_000);
    press(&mut plain, 6, 7);
    command(&mut plain, "CALL63012");
    let title = format!("George's Terminal for DVI {:>6}", include_str!("../VERSION").trim());
    assert!(lcd(&plain).starts_with(&title), "{}", lcd(&plain));
    assert!(!lcd(&plain).contains("REXMGR"));
    blocked(&plain, false);
    launcher_files(plain.clone());
    let mut attached = plain.clone();
    key(&mut attached, 'q');
    attach_dvi(&mut attached, firmware);
    command(&mut attached, "CALL63012");
    assert!(lcd(&attached).contains("Start Disk BASIC"));
    blocked(&attached, true);
    start_disk(&mut attached);
    println!("PASS terminal blocked without DVI or without Disk BASIC");
    let mut without_card = plain.clone();
    key(&mut without_card, 'q');
    command(&mut without_card, "PRINT 3*3");
    assert!(lcd(&without_card).contains(" 9 "));
    key(&mut plain, 'r');
    panel_has(&plain, "Q  Back");
    key(&mut plain, 'q');
    command(&mut plain, "PRINT 42");
    assert!(lcd(&plain).contains(" 42 "));

    readback_faults(fixed.clone(), firmware);
    boot_dvi(&mut fixed, firmware);
    check_disk(&fixed);
    // The remaining 1984 tests use lowercase k as an attribute oracle.
    // Exercise the older controller through its native K-only workflow.
    if original_controller(firmware) {
        press(&mut fixed, 6, 7);
        command(&mut fixed, "CALL63012");
        key(&mut fixed, 'l');
        run(&mut fixed, 6_000_000);
        check_disk(&fixed);
        startup::workflow(&mut fixed);
        println!("PASS 1983 DVI workflow and K-only compatibility suite at {TEST_BAUD}");
        return;
    }
    startup::low_memory(&fixed);
    startup::function_keys(fixed.clone());
    startup::direct_menu(fixed.clone(), firmware);
    hardware_attributes(fixed.clone());
    press(&mut fixed, 6, 7);
    command(&mut fixed, "CALL63012");
    assert!(lcd(&fixed).contains("Unload Disk BASIC"));
    assert!(!lcd(&fixed).contains("REXMGR"));
    auto_off(fixed.clone());
    direct_output(&fixed);
    address_book(fixed.clone());
    cursors(fixed.clone(), 'a');
    cursors(fixed.clone(), 'v');
    variant_stream(fixed.clone());
    variants(fixed.clone());
    browser(fixed.clone());
    retained_modes(fixed.clone());
    detached_entry(fixed.clone());
    printers(fixed.clone());
    printer_stream(fixed.clone());
    ascii_files(fixed.clone());
    dial_ascii(fixed.clone());
    pet_grph(fixed.clone());
    petscii(fixed.clone());
    if env::var_os("TERM_SZ").is_some() {
        let mut m = fixed.clone();
        connect(&mut m, 's');
        let copy = image(&m, 0).to_vec();
        m.dvi_mut().unwrap().mount(1, Some(copy)).unwrap();
        m.set_serial_line(Some(
            model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
                .unwrap(),
        ));
        let printable: Vec<_> = (0..70_001).map(|i| 32 + (i % 95) as u8).collect();
        let mut big = m.clone();
        let (_, lost, full) = big.audit_counts();
        live(&mut big, "1:BIG.DO", &printable);
        let (_, lost_after, full_after) = big.audit_counts();
        assert_eq!((lost_after, full_after), (lost, full));
        // Exercise an independent XMODEM receiver in CRC and checksum mode.
        let mut x = m.clone();
        download(&mut x, "0:TESTX.DO", &vec![65; 450]);
        for crc in [true, false] {
            let mut tx = x.clone();
            xstart(&mut tx, 's', "0:TESTX.DO");
            let mut cmd = std::process::Command::new(env::var("TERM_RZ").unwrap());
            cmd.args(["-q", "--xmodem", "-b"]);
            if crc {
                cmd.arg("-c");
            }
            cmd.arg("xmodem.out");
            pump(&mut tx, cmd, 's', true, false);
            let data = fs::read("xmodem.out").unwrap();
            assert_eq!(&data[..450], &vec![65; 450]);
            assert_eq!(data.len(), 512);
            fs::remove_file("xmodem.out").unwrap();
            println!("PASS lrz --xmodem CRC={crc} 450-byte disk upload at {TEST_BAUD}");
        }
        zmixed(m.clone());
        for dest in ['r', '0', '1'] {
            zlive(m.clone(),dest);
        }
        live(&mut m, "1:YTEST.DO", &vec![66; 2157]);
        live(&mut m, "0:NEWS.DO", b"Hello world!\r\n");
        live(&mut m, "RAM:ZTEST.CO", &bin_data(0));
        live(&mut m, "1:LONG.DO", &vec![65; 2687]);
        live(&mut m, "0:ZBIN.CO", &bin_data(0));
        live(
            &mut m,
            "1:DEMO.BA",
            &[13, 128, 10, 0, 0xa3, 32, 49, 50, 51, 52, 53, 0, 0, 0],
        );
    }
    ktests(fixed.clone());
    xy_tests(fixed.clone());
    save_tests(fixed.clone());
    local_menu(fixed.clone());
    profiles(fixed.clone());
    histories(fixed.clone(), 'a');
    histories(fixed.clone(), 'v');
    terminal(fixed.clone());
    disk_x(fixed.clone());
    println!("PASS fixed ROM 80x25 ANSI and DUMB, F6/F8, redraw at {TEST_BAUD}");
    key(&mut fixed, 'u');
    key(&mut fixed, 'y');
    run(&mut fixed, 6_000_000);
    assert_eq!(himem(&fixed), 62960, "{}", lcd(&fixed));
    assert!(lcd(&fixed).contains("Select:"));
    println!("PASS Disk BASIC unload, REXMGR unavailable");

    machine.attach_rex(fs::read("flash.bin").unwrap());
    run(&mut machine, 12_000_000);
    let m = &mut machine;
    press(m, 6, 7);
    command(m, "CALL 63012");
    run(m, 13_000_000);
    assert!(lcd(m).contains("GTDVI"));
    // MENU with the active REX timer. Enter in the ROM group must run
    // the switcher before the first DVI reset, even without BASIC CALL.
    let active = hooks(m);
    assert_eq!(m.peek_memory(0xfffc), 0);
    command(m, "REXMGR");
    run(m, 13_000_000);
    assert!(lcd(m).contains("REX4.9"));
    m.set_key(MatrixKey::new(8, 1).unwrap(), true);
    key(m, 'i');
    assert!(lcd(m).contains("GTDVI *"));
    press(m, 6, 7);
    run(m, 9_000_000);
    assert_eq!(m.peek_memory(0xfffc), 255);
    assert!(lcd(m).contains("Start blocked"), "{}", lcd(m));
    assert!(lcd(m).contains("Add GTDVI to MENU"));
    key(m, 'l');
    run(m, 6_000_000);
    assert_eq!(hooks(m), active);
    assert!(lcd(m).contains("GTDVI "), "{}", lcd(m));
    let launcher = word(m, 0xf9c6);
    let saved: Vec<_> = (launcher..launcher + 6 + word(m, launcher + 2))
        .map(|i| m.peek_memory(i)).collect();
    file(m, b"GTDVI   ", &saved);

    boot_dvi(m, firmware);
    assert_eq!(himem(m), 62960);
    assert_eq!(hooks(m), active);
    assert_eq!(m.peek_memory(0xf5f6), 0xc9);
    command(m, "GTDVI");
    run(m, 8_000_000);
    assert!(lcd(m).contains("Start blocked"), "{}", lcd(m));
    assert!(!lcd(m).contains("Start Disk BASIC"));
    assert!(!lcd(m).contains("Add GTDVI to MENU"));
    key(m, 'd');
    panel_has(m, "Start blocked");
    key(m, 'q');
    run(m, 5_000_000);
    assert!(lcd(m).contains("Select:"), "{}", lcd(m));
    assert_eq!(hooks(m), active);
    assert_eq!(himem(m), 62960);
    m.set_key(MatrixKey::new(8, 1).unwrap(), true);
    key(m, 'x');
    key(m, 'y');
    assert_eq!(m.peek_memory(0xf5ff), 0xc9);

    let mut wrong = m.clone();
    wrong.reset_card();
    command(&mut wrong, "GTDVI");
    run(&mut wrong, 8_000_000);
    assert!(lcd(&wrong).contains("No GTDVI ROM"), "{}", lcd(&wrong));
    panel_has(&wrong, "Pick ROM");
    assert!(!lcd(&wrong).contains("Unload"));
    key(&mut wrong, 'q');
    run(&mut wrong, 6_000_000);
    assert!(lcd(&wrong).contains("Select:"), "{}", lcd(&wrong));
    assert_eq!(wrong.rex_bank(), 0);
    assert_eq!(himem(&wrong), 62960);

    let mut removed = m.clone();
    press(&mut removed, 6, 7);
    disk_line(&mut removed, r#"KILL "GTDVI""#);
    command(&mut removed, "MENU");
    run(&mut removed, 6_000_000);
    assert!(!lcd(&removed).contains("GTDVI"), "{}", lcd(&removed));
    press(&mut removed, 6, 7);
    command(&mut removed, "CALL63012");
    assert!(lcd(&removed).contains("Add GTDVI to MENU"));
    key(&mut removed, 'l');
    run(&mut removed, 6_000_000);
    file(&removed, b"GTDVI   ", &saved);

    for change in ["POKE64268,0", "CLEAR256,57000"] {
        let mut occupied = m.clone();
        press(&mut occupied, 6, 7);
        command(&mut occupied, change);
        let before = (hooks(&occupied), himem(&occupied));
        command(&mut occupied, "CALL63012");
        assert!(lcd(&occupied).contains("Start blocked"), "{change} {}", lcd(&occupied));
        key(&mut occupied, 'd');
        panel_has(&occupied, "Start blocked");
        key(&mut occupied, 'q');
        assert_eq!((hooks(&occupied), himem(&occupied)), before);
        assert!(lcd(&occupied).contains("Ok"));
    }
    command(m, "GTDVI");
    run(m, 8_000_000);
    assert!(lcd(m).contains("Start Disk BASIC"));
    let mut canceled = m.clone();
    key(&mut canceled, 'd');
    key(&mut canceled, 'n');
    assert_eq!(hooks(&canceled), hooks(m));
    assert_eq!(himem(&canceled), 62960);
    start_disk(m);
    file(m, b"GTDVI   ", &saved);
    assert_eq!(m.rex_bank(), 8);
    startup::detached_unload(m);

    let mut live = m.clone();
    startup::low_memory(m);
    startup::function_keys(m.clone());
    startup::workflow(&mut live);
    startup::recovery(&live,firmware,&saved);
    command(&mut live, "GTDVI");
    run(&mut live, 8_000_000);
    assert!(crt(&live).contains("Unload Disk BASIC") || lcd(&live).contains("Unload Disk BASIC"));
    key(&mut live, 'u');
    key(&mut live, 'y');
    run(&mut live, 8_000_000);
    assert_eq!(himem(&live), 62960);
    assert_eq!(hooks(&live)[1..], [0x7ff3; 3]);
    file(&live, b"GTDVI   ", &saved);
    command(&mut live, "REXMGR");
    run(&mut live, 13_000_000);
    assert!(lcd(&live).contains("REX4.9"));
    press(&mut live, 7, 7);
    run(&mut live, 8_000_000);
    live.reset();
    run(&mut live, 40_000_000);
    assert_eq!(hooks(&live), active);
    assert_eq!(himem(&live), 62960);
    file(&live, b"GTDVI   ", &saved);
    println!("PASS REX Enter, GTDVI, protected reset, refusal, Ctrl-X, DVI, confirmed exit, unload and REXMGR");

    enter_crt(m);
    command(m, "CALL63012");
    assert!(crt(m).contains("Unload Disk BASIC"), "{}", crt(m));
    auto_off(m.clone());
    direct_output(&m);
    address_book(m.clone());
    cursors(m.clone(), 'a');
    cursors(m.clone(), 'v');
    variants(m.clone());
    browser(m.clone());
    printers(m.clone());
    ascii_files(m.clone());
    dial_ascii(m.clone());
    pet_grph(m.clone());
    petscii(m.clone());
    ktests(m.clone());
    xy_tests(m.clone());
    save_tests(m.clone());
    local_menu(m.clone());
    profiles(m.clone());
    histories(m.clone(), 'v');
    terminal(m.clone());
    disk_x(m.clone());
    println!("PASS REX DVI modes, ANSI-BBS serial tests, removal and manager handoff");
    let mut cancel_disk = m.clone();
    key(&mut cancel_disk, 'u');
    key(&mut cancel_disk, 'n');
    command(&mut cancel_disk, "PRINT 7*7");
    assert!(crt(&cancel_disk).contains("49 Ok"));
    assert_eq!(hooks(&cancel_disk), hooks(m));
}

// Independent wire fixtures for the CRC16, single-file ZMODEM profile.
fn zcrc(bytes: &[u8]) -> [u8; 2] {
    let mut crc = 0u16;
    for &b in bytes {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = (crc << 1) ^ if crc & 0x8000 != 0 { 0x1021 } else { 0 };
        }
    }
    crc.to_be_bytes()
}
fn zh(kind: u8, offset: u32) -> Vec<u8> {
    let mut h = vec![kind];
    h.extend(offset.to_le_bytes());
    h.extend(zcrc(&h));
    let mut v = b"**\x18B".to_vec();
    for b in h {
        v.extend(format!("{b:02x}").bytes());
    }
    v.extend(b"\r\n");
    if kind != 3 && kind != 8 {
        v.push(17);
    }
    v
}
fn zd(data: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    zquoted(&mut v, data);
    v.extend([24, 107]);
    zquoted(&mut v, &zcrc(&[data, &[107]].concat()));
    v.push(17);
    v
}
// Independent bitwise reference and exact wire frames for ZBIN32.
fn z32(data: &[u8]) -> [u8; 4] {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ if crc & 1 == 1 { 0xedb88320 } else { 0 };
        }
    }
    (!crc).to_le_bytes()
}
fn zquoted(v: &mut Vec<u8>, bytes: &[u8]) {
    for &b in bytes {
        if b & 0x60 == 0 {
            v.extend([24, b ^ 64]);
        } else {
            v.push(b);
        }
    }
}
fn zb(kind: u8, pos: u32) -> Vec<u8> {
    let mut bytes = vec![kind];
    bytes.extend(pos.to_le_bytes());
    let mut v = b"*\x18C".to_vec();
    zquoted(&mut v, &bytes);
    zquoted(&mut v, &z32(&bytes));
    v
}
fn zp(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut v = zb(kind, 0);
    zquoted(&mut v, data);
    v.extend([24, 107]);
    zquoted(&mut v, &z32(&[data, &[107]].concat()));
    v.push(17);
    v
}
fn zpick(m: &mut Machine, drive: char) {
    transfer(m, 'r', "", 'z');
    assert!(lcd(m).contains("Batch to F1 RAM"), "{}", lcd(m));
    key(m, drive);
}
fn zbatch(mut m: Machine) {
    assert_eq!(z32(b"123456789"), 0xcbf43926u32.to_le_bytes());
    let start = host_screen(&m);
    let ready = zh(1, 0x21000400);
    let first = zp(4, b"readme.txt\0\0");
    zpick(&mut m, 'r');
    paced(&mut m, &[], &ready);
    let mut unsafe_name = m.clone();
    paced(&mut unsafe_name, &zp(4, b"../x.do\0"), &[24; 8]);
    // Flip one decoded header bit while leaving its supplied CRC untouched.
    let mut bad = zb(4, 0);
    bad[4] ^= 1;
    paced(&mut m, &bad, &ready);
    paced(&mut m, &first, &zh(9, 0));
    let mut changed = m.clone();
    paced(&mut changed, &zp(4, b"other.do\0"), &[24; 8]);
    let mut corrupt = zp(10, b"hello");
    let payload = zb(10, 0).len();
    corrupt[payload] ^= 1;
    paced(&mut m, &corrupt, &zh(9, 0));
    paced(&mut m, &zp(10, b"hello"), &zh(3, 5));
    paced(&mut m, &first, &zh(9, 5));
    paced(&mut m, &zb(11, 5), &ready);
    file(&m, b"READMEDO", b"hello\x1a");
    let mut duplicate = m.clone();
    paced(&mut duplicate, &zp(4, b"README.DO\0"), &[24; 8]);
    file(&duplicate, b"READMEDO", b"hello\x1a");
    let mut cancelled = m.clone();
    paced(&mut cancelled, &zp(4, b"later.do\0"), &zh(9, 0));
    paced(&mut cancelled, &zp(10, b"incomplete"), &zh(3, 10));
    let ptr = word(&cancelled, 0xfbb6);
    press(&mut cancelled, 6, 3);
    paced(&mut cancelled, &[], &[24; 8]);
    assert_eq!(word(&cancelled, 0xfbb6), ptr);
    file(&cancelled, b"READMEDO", b"hello\x1a");
    // A later file may switch back to CRC16. Empty text is legal.
    paced(&mut m, &[zh(4, 0), zd(b"empty.do\0")].concat(), &zh(9, 0));
    paced(&mut m, &zh(11, 0), &ready);
    paced(&mut m, &zh(8, 0), &zh(8, 0));
    input(&mut m, b"OO");
    file(&m, b"EMPTY DO", b"\x1a");
    transfer(&mut m, 's', "README.DO,EMPTY.DO", 'z');
    paced(&mut m, &[], &zh(0, 0));
    paced(&mut m, &ready, &zp(4, b"README.DO\0\0"));
    let data = zp(10, b"hello");
    paced(&mut m, &zh(9, 0), &data);
    paced(&mut m, &zh(9, 0), &data);
    paced(&mut m, &zh(3, 5), &zb(11, 5));
    let narrow = zh(1, 1024);
    paced(&mut m, &narrow, &[zh(4, 0), zd(b"EMPTY.DO\0\0")].concat());
    paced(&mut m, &zh(9, 0), &zh(11, 0));
    paced(&mut m, &ready, &zh(8, 0));
    paced(&mut m, &zh(8, 0), b"OO");
    run(&mut m, 1_000_000);
    assert!(lcd(&m).contains("Transfer complete"), "{}", lcd(&m));
    assert_eq!(host_screen(&m), start);
    println!("PASS ZMODEM {TEST_BAUD} CRC32 wire, retries, batch, collision, cancel, empty file and fallback, bank {}",m.rex_bank());
}
fn zmixed(mut m: Machine) {
    use std::process::Command;
    fs::create_dir("zmix").unwrap();
    let names = ["ram1.do", "d0.co", "d1.txt", "ram2.do"];
    let contents = [
        b"ram1".to_vec(),
        bin_data(0),
        vec![b'1'; 1030],
        b"last".to_vec(),
    ];
    for (i, dest) in ['r', '0', '1', 'r'].into_iter().enumerate() {
        fs::write(names[i], &contents[i]).unwrap();
        zpick(&mut m, dest);
        let mut cmd = Command::new(env::var("TERM_SZ").unwrap());
        cmd.args(["-q", "-b", names[i]]);
        pump(&mut m, cmd, 'r', false, false);
    }
    transfer(&mut m, 's', "RAM:RAM1.DO,0:D0.CO,1:D1.DO,RAM:RAM2.DO", 'z');
    let mut cmd = Command::new(env::var("TERM_RZ").unwrap());
    cmd.args(["-q", "-b", "-u"]).current_dir("zmix");
    pump(&mut m, cmd, 's', false, false);
    for (i, name) in ["RAM1.DO", "D0.CO", "D1.DO", "RAM2.DO"].iter().enumerate() {
        assert_eq!(fs::read(format!("zmix/{name}")).unwrap(), contents[i]);
    }
    println!("PASS lrzsz four-file mixed RAM and both drives ZMODEM send");
}

fn zlive(mut m: Machine, dest: char) {
    use std::process::Command;
    let dir = format!("zrecv-{dest}");
    fs::create_dir(&dir).unwrap();
    let data = bin_data(1);
    let text = vec![b'Z'; 1061];
    fs::write("zraw.co", &data).unwrap();
    fs::write("zlog.txt", &text).unwrap();
    let mut send = Command::new(env::var("TERM_SZ").unwrap());
    send.args(["-q", "-b", "zraw.co", "zlog.txt"]);
    let program = [13u8, 128, 10, 0, 0xa3, 32, 49, 50, 51, 52, 53, 0, 0, 0];
    if dest != 'r' {
        fs::write("zprog.ba", program).unwrap();
        send.arg("zprog.ba");
    }
    zpick(&mut m, dest);
    pump(&mut m, send, 'r', false, false);
    let prefix = if dest == 'r' {
        "RAM"
    } else if dest == '0' {
        "0"
    } else {
        "1"
    };
    let mut files = format!("{prefix}:ZRAW.CO,{prefix}:ZLOG.DO");
    if dest != 'r' {
        files.push_str(&format!(",{prefix}:ZPROG.BA"));
    }
    transfer(&mut m, 's', &files, 'z');
    let mut receive = Command::new(env::var("TERM_RZ").unwrap());
    receive.args(["-q", "-b", "-u"]).current_dir(&dir);
    pump(&mut m, receive, 's', false, false);
    assert_eq!(fs::read(format!("{dir}/ZRAW.CO")).unwrap(), data);
    assert_eq!(fs::read(format!("{dir}/ZLOG.DO")).unwrap(), text);
    if dest != 'r' {
        assert_eq!(fs::read(format!("{dir}/ZPROG.BA")).unwrap(), program);
    }
    println!("PASS lrzsz ZMODEM {TEST_BAUD} batch both ways {prefix}");
}

fn zmodem(mut m: Machine) {
    let initial = m.dvi().map(|_| host_screen(&m));
    transfer(&mut m, 'r', "LOCAL.DO", 'z');
    peer(&mut m, b"", &zh(1, 0x21000400));
    let offer = [zh(4, 0), zd(b"other.txt\0\0")].concat();
    peer(&mut m, &offer, &zh(9, 0));
    let mut abort = m.clone();
    press(&mut abort, 6, 3);
    peer(&mut abort, b"", &[24; 8]);
    assert!(lcd(&abort).contains("Cancelled"));
    if initial.is_some() {
        let mut bad = abort.clone();
        let dir = image(&bad, 0)[92160..96768].to_vec();
        transfer(&mut bad, 'r', "0:SHORT.CO", 'z');
        check_peer(&mut bad, b"", &zh(1, 0x21000400));
        peer(&mut bad, &offer, &zh(9, 0));
        // The header promises four payload bytes but only two arrived.
        peer(
            &mut bad,
            &[zh(10, 0), zd(&[0, 144, 4, 0, 0, 144, 1, 2])].concat(),
            &zh(3, 8),
        );
        peer(&mut bad, &zh(11, 8), &[24; 8]);
        assert!(lcd(&bad).contains("Invalid"));
        assert_eq!(&image(&bad, 0)[92160..96768], dir);
    }
    let bytes = b"A\x11\x13\x18B\r\n";
    let n = bytes.len() as u32;
    let frame = [zh(10, 0), zd(bytes)].concat();
    let mut corrupt = frame.clone();
    corrupt[21] ^= 1;
    input(&mut m, &corrupt);
    run(&mut m, 2_000_000);
    expect_output(&mut m, &zh(9, 0));
    peer(&mut m, &frame, &zh(3, n));
    peer(&mut m, &zh(11, n), &zh(1, 0x21000400));
    peer(&mut m, &offer, &zh(5, 0));
    peer(&mut m, &zh(8, 0), &zh(8, 0));
    peer(&mut m, b"OO", b"");
    file(&m, b"LOCAL DO", &[&bytes[..], &[26]].concat());
    transfer(&mut m, 's', "LOCAL.DO", 'z');
    peer(&mut m, b"", &zh(0, 0));
    peer(
        &mut m,
        &zh(1, 1024),
        &[zh(4, 0), zd(b"LOCAL.DO\0\0")].concat(),
    );
    peer(&mut m, &zh(9, 0), &frame);
    peer(&mut m, &zh(9, 0), &frame);
    peer(&mut m, &zh(3, n), &zh(11, n));
    peer(&mut m, &zh(1, 1024), &zh(8, 0));
    peer(&mut m, &zh(8, 0), b"OO");
    assert!(lcd(&m).contains("Transfer complete"), "{}", lcd(&m));
    if let Some(h) = initial {
        assert_eq!(host_screen(&m), h);
    }
    println!("PASS ZMODEM send, receive, CRC retry, replay, quoting, cancel and skip");
}

fn pump(m: &mut Machine, mut cmd: std::process::Command, dir: char, batch: bool, kermit: bool) {
    use std::{
        io::{Read, Write},
        process::Stdio,
        sync::mpsc,
        thread,
    };
    let probe = env::var("GTDVI_Z_PROBE").ok();
    let rts = probe.as_deref() == Some("rts");
    let tail = if rts {
        let limit = env::var("GTDVI_Z_TAIL").unwrap_or_else(|_| "32".into());
        limit.parse::<usize>().ok().filter(|&n| n > 0).expect("positive RTS backlog")
    } else {
        0
    };
    let start = m.cycles();
    let before = m.audit_counts();
    let mut proc = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = proc.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = [0; 4096];
        while let Ok(n) = pipe.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut k_in = Vec::new();
    let mut k_wire = Vec::new();
    let mut z_wire = Vec::new();
    // At 2400 baud a 70,001-byte upload alone takes over 290 seconds.
    for _ in 0..if !batch && !kermit { 22000 } else { 6000 } {
        let mut out = [0u8; 512];
        let n = m.read_serial(&mut out);
        if n > 0 {
            if kermit {
                k_wire.extend_from_slice(&out[..n]);
            } else if !batch && dir == 's' {
                z_wire.extend_from_slice(&out[..n]);
            }
            let _ = proc.stdin.as_mut().unwrap().write_all(&out[..n]);
        }
        // lrz checks for silence after EOT using the wall clock. The
        // emulated CPU runs faster than real time and would retry early.
        let reply = if kermit && n == 0 {
            rx.recv_timeout(std::time::Duration::from_millis(2)).ok()
        } else if batch && dir == 's' && n == 0 {
            rx.recv_timeout(std::time::Duration::from_millis(12)).ok()
        } else {
            None
        };
        for v in reply.into_iter().chain(rx.try_iter()) {
            if kermit {
                k_in.extend_from_slice(&v);
            }
            if !kermit && !batch && dir == 'r' {
                z_wire.extend_from_slice(&v);
            }
            let mut left = &v[..];
            let mut held = 0;
            while !left.is_empty() {
                let n = if rts && m.rts_paused() {
                    held += 1024;
                    assert!(held < 50_000_000, "RTS stuck");
                    0
                } else if rts {
                    held = 0;
                    m.receive_serial_bounded(left, tail)
                } else {
                    m.receive_serial(left)
                };
                left = &left[n..];
                if !left.is_empty() {
                    run(m, if rts { 1024 } else { 100_000 });
                }
            }
        }
        run(m, 100_000);
        if proc.try_wait().unwrap().is_some() && lcd(m).contains("Transfer complete") {
            break;
        }
    }
    if probe.is_some() {
        let after = m.audit_counts();
        println!("dir={dir} cycles={} overruns={} full={}",
            m.cycles() - start, after.1 - before.1, after.2 - before.2);
    }
    if !batch && !kermit {
        // Inspect the sender in either direction, independent of pipe chunks.
        assert!(z_wire.windows(3).any(|w| w == b"*\x18C"), "no ZBIN32 from {dir}");
    }
    if kermit {
        let sender = if dir == 'r' { &k_in } else { &k_wire };
        let sizes: Vec<_> = sender
            .windows(7)
            .filter(|w| w[..2] == [1, 32] && w[3] == b'D')
            .map(|w| {
                assert_eq!(kfold(&w[1..6]), w[6]);
                usize::from(w[4] - 32) * 95 + usize::from(w[5] - 32)
            })
            .collect();
        // GTDVI's first S or Y packet reports the local workspace tier.
        let limit = if k_wire[1] == 48 {
            assert_eq!(&k_wire[13..15], &[34, 33]);
            usize::from(k_wire[15] - 32) * 95 + usize::from(k_wire[16] - 32)
        } else {
            94
        };
        if limit == 94 {
            assert!(sizes.is_empty());
        } else {
            assert!(sizes.iter().any(|&n| n > limit/2), "no large packets {sizes:?}");
            assert!(sizes.iter().all(|&n| n <= limit));
        }
        println!("PASS C-Kermit {dir} limit {limit}, extended lengths {sizes:?}");
        // Our last packet must be a CRC-protected Break or its ACK.
        let end = &k_wire[k_wire.len() - 8..];
        assert_eq!(
            end,
            kp3(end[2] - 32, if dir == 's' { b'B' } else { b'Y' }, &[])
        );
    }
    let status = proc.try_wait().unwrap();
    if status.is_none() {
        let _ = proc.kill();
        let _ = proc.wait();
    }
    assert!(
        status.is_some_and(|s| s.success()),
        "{dir} {status:?} {}",
        lcd(m)
    );
    assert!(lcd(m).contains("Transfer complete"), "{}", lcd(m));
}
fn live(m: &mut Machine, path: &str, payload: &[u8]) {
    use std::process::Command;
    let batch = path == "1:YTEST.DO";
    fs::write(if batch { "ytest.do" } else { "source" }, payload).unwrap();
    if batch {
        fs::write("second.do", b"Second file").unwrap();
        fs::create_dir("received").unwrap();
    }
    let host = m.dvi().map(|_| host_screen(m));
    for dir in ['r', 's'] {
        if batch && dir == 'r' {
            press(m, 7, 6);
            run(m, 800_000);
            key(m, 'r');
            key(m, 'y');
            key(m, '1');
        } else if batch {
            transfer(m, dir, "1:YTEST.DO,1:SECOND.DO", 'y');
        } else {
            transfer(m, dir, path, 'z');
        }
        let mut cmd =
            Command::new(env::var(if dir == 'r' { "TERM_SZ" } else { "TERM_RZ" }).unwrap());
        cmd.args(["-q", "-b"]);
        if batch {
            cmd.arg("--ymodem");
            if dir == 'r' {
                cmd.args(["-k", "ytest.do", "second.do"]);
            } else {
                cmd.arg("-u").current_dir("received");
            }
        } else if dir == 'r' {
            if env::var("GTDVI_Z_PROBE").as_deref() == Ok("window") {
                cmd.args(["-w", "1024"]);
            }
            cmd.arg("source");
        }
        pump(m, cmd, dir, batch, false);
        if let Some(ref h) = host {
            assert_eq!(h, &host_screen(m));
        }
    }
    let name = path.split(':').last().unwrap();
    let dir = if batch {
        Path::new("received")
    } else {
        Path::new(".")
    };
    assert_eq!(fs::read(dir.join(name)).unwrap(), payload);
    if batch {
        assert_eq!(fs::read(dir.join("SECOND.DO")).unwrap(), b"Second file");
    }
    println!("PASS lrzsz {}", path);
}

fn history_toggle(m: &mut Machine) {
    press(m, 7, 4);
    run(m, 6_000_000);
}
fn history_stream(m: &mut Machine, b: &[u8]) {
    for part in b.chunks(800) {
        assert_eq!(m.receive_serial(part), part.len());
        run(m, part.len() as u64 * 10240 + 3000000);
    }
}
fn assert_live_screen(m: &Machine, r: &Machine) {
    let a = host_screen(m);
    let b = host_screen(r);
    if a != b {
        for i in 0..25 {
            if a.0[i * 80..i * 80 + 80] != b.0[i * 80..i * 80 + 80] {
                println!(
                    "row {} got {:?} want {:?}",
                    i + 1,
                    String::from_utf8_lossy(&a.0[i * 80..i * 80 + 80]),
                    String::from_utf8_lossy(&b.0[i * 80..i * 80 + 80])
                );
            }
        }
        panic!(
            "cursor {:04x} want {:04x} labels {} {} attrs {} {}",
            a.1, b.1, a.2, b.2, a.3, b.3
        );
    }
}
// Check live DVI readback, history's packed row and offscreen edits against
// the same independent text and per-cell attribute expectations.
fn edited_rows(mut direct: Machine, mode: char) {
    input(&mut direct, b"\x1bc\x1b[3;1H123456\x1b[44mABCD\x1b[0mXYZ");
    let mut recording = direct.clone();
    history_toggle(&mut recording);
    key(&mut recording, '4');
    let mut browsing = recording.clone();
    history_toggle(&mut browsing);
    let frozen = history_row(&browsing, 3);
    for (cmd, want, marks) in [
        (
            &b"\x1b[3;4H\x1b[2@"[..],
            "123  456ABCDXYZ",
            &[9, 10, 11, 12][..],
        ),
        (b"\x1b[6G\x1b[P", "123  56ABCDXYZ", &[8, 9, 10, 11]),
        (b"\x1b[9G\x1b[2X", "123  56A  DXYZ", &[8, 11]),
    ] {
        for guest in [&mut direct, &mut recording, &mut browsing] {
            input(guest, cmd);
        }
        assert_eq!(history_row(&browsing, 3), frozen);
        let mut restored = browsing.clone();
        history_toggle(&mut restored);
        for guest in [&direct, &recording, &restored] {
            let row = history_row(guest, 3);
            assert_eq!(
                &row[1..81],
                format!("{want:<80}").as_bytes(),
                "{mode} {cmd:?}"
            );
            for col in 1..=80 {
                assert_eq!(
                    row[80 + col] & 3,
                    1 + 2 * u8::from(marks.contains(&col)),
                    "{mode} col {col} {cmd:?}"
                );
            }
        }
        assert_live_screen(&recording, &direct);
        assert_live_screen(&restored, &direct);
    }
    if mode == 'a' {
        // Save inverse at column 80, change style and position, then restore.
        // No physical scroll or double advance during frozen history.
        for guest in [&mut direct, &mut recording, &mut browsing] {
            peer(
                guest,
                b"\x1b[5;80H\x1b[7m\x1b7\x1b[0m\x1b[H\x1b8A\r\nB\x1b[0m\x1b[6n",
                b"\x1b[6;2R",
            );
        }
        let mut restored = browsing.clone();
        history_toggle(&mut restored);
        for guest in [&direct, &recording, &restored] {
            for (r, c, glyph) in [(5, 80, b'A'), (6, 1, b'B')] {
                let row = history_row(guest, r);
                assert_eq!(row[c], glyph);
                assert_eq!(row[80 + c] & 3, 3);
            }
        }

        // REP repeats the source mapping. SGR 7 reverses the cell modifier.
        // Force a row readback and repaint by inserting at the left edge.
        for guest in [&mut direct, &mut recording, &mut browsing] {
            peer(
                guest,
                b"\x1b[8;1H\xb0\xb1\xb2\x1b[2b!\x1b[7m\xb2?\x1b[0m\r\x1b[@\x1b[9;80H\xb2X\x1b[6n",
                b"\x1b[10;2R",
            );
        }
        let mut restored = browsing.clone();
        history_toggle(&mut restored);
        for guest in [&direct, &recording, &restored] {
            let row = history_row(guest, 8);
            assert_eq!(&row[1..10], b" \x8c\xff\x8c\x8c\x8c!\x8c?");
            assert_eq!(
                row[81..90].iter().map(|a| a & 3).collect::<Vec<_>>(),
                [1, 1, 1, 3, 3, 3, 1, 1, 3]
            );
            let edge = history_row(guest, 9);
            assert_eq!((edge[80], edge[160] & 3), (0x8c, 3));
            let next = history_row(guest, 10);
            assert_eq!((next[1], next[81] & 3), (b'X', 1));
        }
        // Confirm shapes in the 8x8 pixels, independently of character codes.
        for guest in [&mut direct, &mut recording, &mut browsing] {
            input(
                guest,
                b"\x1b[11;1H\xdb\xdc\xdd\xde\xdf\xb0\xb1\xb2\xda\xc4\xbf\x1b[12;1H",
            );
        }
        let pixels = direct.dvi().unwrap().framebuffer();
        let mut density = [0; 3];
        for y in 0..8 {
            for x in 0..8 {
                let ink = |cell: usize| pixels[(80 + y) * 640 + cell * 8 + x] == 0;
                assert!(ink(0));
                assert_eq!(ink(1), y >= 4);
                assert_eq!(ink(2), x < 4);
                assert_eq!(ink(3), x >= 4);
                assert_eq!(ink(4), y < 4);
                assert_ne!(ink(5), ink(7));
                for i in 0..3 {
                    density[i] += usize::from(ink(5 + i));
                }
                assert_eq!(ink(8), (y == 3 && x >= 3) || (x == 3 && y >= 3));
                assert_eq!(ink(9), y == 3);
                assert_eq!(ink(10), (y == 3 && x <= 3) || (x == 3 && y >= 3));
            }
        }
        assert_eq!(density, [14, 32, 50]);
        println!("PASS CP437 native shapes, inverse, REP, editing, edge and frozen history");
    }
    let changes = b"\x1b[S\x1b[2T\x1b[3;8H\x1b[2I*\x1b[3b\x1b[6n";
    for guest in [&mut direct, &mut recording, &mut browsing] {
        peer(guest, changes, b"\x1b[3;21R");
    }
    assert_eq!(history_row(&browsing, 3), frozen);
    history_toggle(&mut browsing);
    assert_live_screen(&recording, &direct);
    assert_live_screen(&browsing, &direct);
    expect_cells(&direct, 3, 17, b"****");
    expect_cells(&direct, 4, 1, b"123  56A  DXYZ");
    assert_eq!(history_row(&browsing, 4), history_row(&direct, 4));
    println!("PASS {mode} character edits and attributes on DVI, recording and frozen history");
}

// test.py validates original.img against the known 1983 disk hash.
fn original_controller(firmware: &Path) -> bool {
    Path::new("original.img").exists()
        && fs::read("original.img").unwrap() == fs::read(firmware.join("DVI.DAT")).unwrap()
}

// The test adapter substitutes unsupported requests at the DVI interface.
// The Z80 still consumes each byte from the PPI with its firmware intact.
fn readback_faults(mut base: Machine, firmware: &Path) {
    attach_dvi(&mut base, firmware);
    let original = Path::new("original.img").exists();
    if !original {
        eprintln!("SKIP 1983 DVI disk (see --original-dvi)");
    }
    let legacy = original_controller(firmware);
    for variant in ["1984", "1983", "silent k", "silent both"] {
        if legacy && matches!(variant, "1984" | "silent k") {
            continue;
        }
        if variant == "1983" && !original {
            continue;
        }
        let silent_all = variant == "silent both";
        let mut boot = base.clone();
        if variant == "1983" {
            let disk = fs::read("original.img").unwrap();
            boot.dvi_mut().unwrap().mount(0, Some(disk)).unwrap();
        }
        boot.dvi_mut().unwrap().silent_reads = [variant == "silent k" || silent_all, silent_all];
        boot.reset();
        run(&mut boot, 40_000_000);
        check_disk(&boot);
        press(&mut boot, 6, 7);
        command(&mut boot, "CALL63012");
        for mode in ['a', 'p'] {
            let mut m = boot.clone();
            connect(&mut m, mode);
            m.set_serial_line(Some(
                model100_core::SerialLineSettings::new(
                    TEST_BAUD,
                    8,
                    model100_core::SerialParity::None,
                    1,
                )
                .unwrap(),
            ));
            if variant == "silent k" && mode == 'a' {
                // The K-only viewer needs extra space to preserve displaced
                // rows. Leave enough for recording but too little for viewing.
                let mut low = m.clone();
                let free = word(&low, H_SP) - word(&low, 0xfbb6);
                let fill = vec![b'A'; ((free - 6200) / 128 * 128) as usize];
                download(&mut low, "RAM:FILL.DO", &fill);
                history_toggle(&mut low);
                fk(&mut low, 2);
                run(&mut low, 6_000_000);
                history_allocation(&low, 4096);
                history_stream(&mut low, &b"history\r\n".repeat(50));
                history_toggle(&mut low);
                panel_has(&low, "Not enough RAM to view");
                fk(&mut low, 4);
                panel_has(&low, "stop recording");
                fk(&mut low, 8);
                panel_has(&low, "Not enough RAM to view");
                history_allocation(&low, 4096);
                fk(&mut low, 4);
                key(&mut low, 'y');
                panel_has(&low, "History off");
                history_allocation(&low, 0);
                file(&low, b"FILL  DO", &[fill, vec![26]].concat());
                println!("PASS low-memory history confirmation, cancel, release and RAM file");
            }
            if variant == "1983" && mode == 'p' {
                let mut page = m.clone();
                let disk = image(&page, 0).to_vec();
                page.dvi_mut().unwrap().mount(1, Some(disk)).unwrap();
                frozen_page(page);
            }
            input(&mut m, b"EXISTING");
            let screen = host_screen(&m);
            if variant == "1983" || variant == "1984" {
                let old = variant == "1983";
                let mut probe = m.clone();
                for pass in 0..3 {
                    let before = probe.dvi().unwrap().read_commands;
                    history_toggle(&mut probe);
                    fk(&mut probe, 2);
                    run(&mut probe, 6_000_000);
                    panel_has(&probe, "Recording history");
                    let after = probe.dvi().unwrap().read_commands;
                    let delta = [after[0] - before[0], after[1] - before[1]];
                    if old {
                        assert_eq!(delta, [usize::from(pass != 1), 1]);
                    } else {
                        assert_eq!(delta, [25, 0]);
                    }
                    history_toggle(&mut probe);
                    fk(&mut probe, 4);
                    key(&mut probe, 'y');
                    history_allocation(&probe, 0);
                    if pass == 1 {
                        restart(&mut probe, mode);
                    }
                }
                println!("PASS {variant} {mode} command counts on first read, repeat and restart");
                if !old {
                    continue;
                }
            }
            if !silent_all && mode == 'a' {
                let mut saved = m.clone();
                save_prompt(&mut saved, 's');
                save_name(&mut saved, "0:DUMP", "Screen saved");
                upload(
                    &mut saved,
                    "0:DUMP.DO",
                    format!("EXISTING{}", "\r\n".repeat(25)).as_bytes(),
                );
                history_allocation(&saved, 0);
                // Save learned K without history. Printing must share that choice.
                let mut pr = saved.clone();
                let before = pr.dvi().unwrap().read_commands;
                pr.printer(0, 0);
                for n in [6, 3, 1] {
                    fk(&mut pr, n);
                }
                run(&mut pr, 8_000_000);
                assert_eq!(
                    pr.paper(),
                    format!("EXISTING{}", "\r\n".repeat(25)).as_bytes()
                );
                history_allocation(&pr, 0);
                assert_eq!(pr.dvi().unwrap().read_commands, [before[0], before[1] + 1]);
            }
            // A snapshot must not lose the bytes arriving during the
            // timeout, K request and full-screen reply.
            if !silent_all {
                let mut busy = m.clone();
                let mut plain = m.clone();
                let traffic = b"CAPTURE 1234567890\r\n".repeat(25);
                history_stream(&mut plain, &traffic);
                history_toggle(&mut busy);
                let before = busy.audit_counts();
                assert_eq!(busy.receive_serial(&traffic), traffic.len());
                fk(&mut busy, 2);
                run(&mut busy, 9_000_000);
                panel_has(&busy, "K copy OK");
                assert_eq!(host_screen(&busy), host_screen(&plain));
                assert_eq!(
                    busy.audit_counts(),
                    (before.0 + traffic.len() as u64, before.1, before.2)
                );
            }
            history_toggle(&mut m);
            fk(&mut m, 3);
            run(&mut m, 6_000_000);
            assert_eq!(host_screen(&m), screen);
            if silent_all {
                panel_has(&m, "DVI read failed");
                history_allocation(&m, 0);
                history_toggle(&mut m);
                fk(&mut m, 4);
                panel_has(&m, "Enable history");
                assert!(!lcd(&m).contains("Fresh"));
                fk(&mut m, 8);
                assert_eq!(host_screen(&m), screen);
                history_allocation(&m, 0);
                input(&mut m, b"NEW");
                assert_eq!(&host_screen(&m).0[..11], b"EXISTINGNEW");
                println!("PASS both commands silent, screen kept and input resumed in {mode}");
                continue;
            }
            panel_has(&m, "K copy OK");
            history_allocation(&m, 8192);
            let expected = host_screen(&m);
            history_toggle(&mut m);
            history_toggle(&mut m);
            assert_eq!(host_screen(&m), expected);
            if mode == 'a' {
                let mut save = m.clone();
                save_prompt(&mut save, 's');
                save_name(&mut save, "0:VIEW", "Screen saved");
                upload(
                    &mut save,
                    "0:VIEW.DO",
                    format!("EXISTING{}", "\r\n".repeat(25)).as_bytes(),
                );
            }
            let lines = (1..=90)
                .map(|i| format!("ROW {i:02}\r\n"))
                .collect::<String>();
            history_stream(&mut m, lines.as_bytes());
            // Existing frozen rows must survive a round trip through the
            // entire ring, even when the active page changes underneath.
            let mut reference = m.clone();
            let before = m.audit_counts();
            let input = b"LIVE DATA\r\n".repeat(65);
            history_stream(&mut reference, &input);
            history_toggle(&mut m);
            panel_has(&m, "F5 Live");
            let frozen = host_screen(&m).0;
            assert_eq!(m.receive_serial(&input), input.len());
            press(&mut m, 5, 6);
            run(&mut m, 2_000_000);
            assert!(m.serial_input_pending());
            let width = m.dvi().unwrap().columns();
            assert_eq!(&host_screen(&m).0[width..width * 24], &frozen[..width * 23]);
            history_key(&mut m, 5, 7);
            assert_eq!(host_screen(&m).0, frozen);
            history_key(&mut m, 7, 0);
            run(&mut m, 15_000_000);
            assert_ne!(host_screen(&m).0, frozen);
            history_key(&mut m, 7, 1);
            run(&mut m, 15_000_000);
            assert_eq!(host_screen(&m).0, frozen);
            history_toggle(&mut m);
            run(&mut m, 4_000_000);
            assert_live_screen(&m, &reference);
            assert_eq!(
                m.audit_counts(),
                (before.0 + input.len() as u64, before.1, before.2)
            );
            println!(
                "PASS {variant} {width} columns, K silent={silent_all}, {} live bytes, RAM history at {TEST_BAUD}",
                input.len()
            );
        }
    }
}

fn histories(mut m: Machine, mode: char) {
    connect(&mut m, mode);
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    edited_rows(m.clone(), mode);
    if mode == 'v' && m.rex_bank() == 0 {
        history_memory(m.clone());
    }
    if mode == 'a' {
        let mut single = m.clone();
        input(
            &mut single,
            b"existing\x1b[7m inverse\x1b[0m\x1b[25;1Hbottom",
        );
        let mut reference = single.clone();
        history_toggle(&mut single);
        key(&mut single, 's');
        let before = host_screen(&single).0;
        history_toggle(&mut single);
        history_key(&mut single, 5, 6);
        assert!(lcd(&single).contains("01-25/25"), "{}", lcd(&single));
        assert_eq!(host_screen(&single).0, before);
        history_toggle(&mut single);
        assert_live_screen(&single, &reference);
        assert_eq!(history_row(&single, 1), history_row(&reference, 1));
        history_toggle(&mut single);
        let data = b"\r\nfull screen".repeat(40);
        history_stream(&mut single, &data);
        history_stream(&mut reference, &data);
        assert_eq!(host_screen(&single).0, before);
        history_toggle(&mut single);
        assert_live_screen(&single, &reference);
    }
    let mut normal = m.clone();
    history_toggle(&mut m);
    key(&mut m, if mode == 'v' { '8' } else { '4' });
    let lines = (1..=55)
        .map(|i| format!("Test row {i:02} abcdefghij\r\n"))
        .collect::<String>();
    history_stream(&mut normal, lines.as_bytes());
    history_stream(&mut m, lines.as_bytes());
    assert_live_screen(&m, &normal);
    history_navigation(m.clone(), mode);
    if mode == 'v' && m.rex_bank() == 0 {
        history_deep(m.clone(), normal.clone());
    }
    let b = (56..=126)
        .map(|i| format!("Live row {i:03} in background from BBS.\r\n"))
        .collect::<String>();
    let bytes = b.as_bytes();
    assert_eq!(bytes.len(), 2698);
    // The UART has 1024 bytes of wire capacity. Refill before the last
    // byte leaves the wire so opening and closing both overlap traffic.
    history_stream(&mut normal, bytes);
    assert_eq!(m.receive_serial(&bytes[..800]), 800);
    press(&mut m, 7, 4);
    run(&mut m, 6_000_000);
    assert!(lcd(&m).contains("F5 Live"));
    let page = host_screen(&m).0;

    assert!(m.serial_input_pending());
    assert_eq!(m.receive_serial(&bytes[800..1400]), 600);
    // Move while the wire stays busy. The frozen viewport must be
    // reversible even after more than a full live screen has arrived.
    history_key(&mut m, 5, 6);
    let last = if mode == 'v' { 24 } else { 25 };
    assert_eq!(&host_screen(&m).0[80..last * 80], &page[..(last - 1) * 80]);
    assert!(m.serial_input_pending());
    assert_eq!(m.receive_serial(&bytes[1400..2000]), 600);
    history_key(&mut m, 5, 7);
    assert_eq!(host_screen(&m).0, page);
    assert!(m.serial_input_pending());
    assert_eq!(m.receive_serial(&bytes[2000..]), bytes.len() - 2000);
    press(&mut m, 7, 4);
    run(&mut m, 15_000_000);
    assert_live_screen(&m, &normal);
    history_toggle(&mut m);
    assert_eq!(host_screen(&m), host_screen(&normal));
    for i in 0..last - 1 {
        expect_cells(
            &m,
            i + 1,
            1,
            format!("Live row {:03} in background from BBS.", 128 - last + i).as_bytes(),
        );
    }
    let frozen = host_screen(&m).0;
    peer(
        &mut m,
        b"\x1b[6n",
        if mode == 'v' {
            b"\x1b[24;1R"
        } else {
            b"\x1b[25;1R"
        },
    );
    for b in [&b"\x1b[2J\x1b[5;30Hhello\x1b[7mWORLD\x1b[0m\x1b[5;33H\x1b[K\x1b[1;1HTOP\x1b[11;2HHELLO\x1b[24;60HEND"[..],b"\x1b[6;1H\x1b[Lhello\x1b[2M\x1b[17;39HWorld", b"\x1b[4;16r\x1b[16;1Hone\r\ntwo\r\nthree\x1b[4;1H\x1bM\x1b[r\x1b[9;30H\x1b[7mrev"]{
    input(&mut normal,b);input(&mut m,b);
 }
    assert_eq!(host_screen(&m).0, frozen);
    peer(&mut m, b"\x1b[6n", b"\x1b[9;33R");
    history_toggle(&mut m);
    assert_live_screen(&m, &normal);
    let expected = history_row(&normal, 9);
    assert_ne!(expected[81], expected[110]);
    assert_eq!(history_row(&m, 9), expected);
    history_toggle(&mut m);
    history_toggle(&mut m);
    assert_eq!(history_row(&m, 9), expected);
    println!(
        "PASS {mode} scrollback, continuous {TEST_BAUD} baud, 2698 bytes, history wrap, cursor and inverse"
    );
}
fn history_deep(mut m: Machine, mut normal: Machine) {
    // Fill and wrap all 64 older rows. Keep one inverse run on the
    // bottom edge so it must travel through RAM and back to the CRT.
    let fill = (56..=115)
        .map(|i| format!("Row {i:03} abcdefghij\r\n"))
        .collect::<String>()
        + "\x1b[7mBOTTOM\x1b[0m";
    for machine in [&mut m, &mut normal] {
        history_stream(machine, fill.as_bytes());
    }
    assert_live_screen(&m, &normal);
    let page = host_screen(&m).0;
    let edge = history_row(&m, 24);
    history_toggle(&mut m);
    assert_eq!(host_screen(&m).0, page);
    // H_BACK advances before the last row is painted. Wait for H_BUSY
    // to clear after the 64-row move, including 9600-baud UART service.
    let oldest = |back: &mut Machine| {
        history_key(back, 7, 0);
        for _ in 0..45 {
            if back.peek_memory(0xf7c6) == 0 {
                break;
            }
            run(back, 100_000);
        }
        assert_eq!(back.peek_memory(0xf7c6), 0, "history repaint timed out");
    };
    let mut back = m.clone();
    oldest(&mut back);
    for i in 0..24 {
        expect_cells(
            &back,
            i + 1,
            1,
            format!("Test row {:02} abcdefghij", 29 + i).as_bytes(),
        );
    }
    history_toggle(&mut back);
    run(&mut back, 7_000_000);
    assert_live_screen(&back, &normal);
    history_toggle(&mut back);
    oldest(&mut back);
    verify_page(&back, 29);
    // Feed continuously during two page moves in each direction and
    // a final page back, returning live from an older page.
    let traffic = (1..=125)
        .map(|i| format!("Incoming {i:03} abcdefghijklmnopqrstuv\x1b[6n\r\n"))
        .collect::<String>();
    history_stream(&mut normal, traffic.as_bytes());
    let mut wire = traffic.as_bytes();
    for (idx, (col, row)) in [(5, 4), (5, 4), (5, 5), (5, 5), (5, 4), (7, 4)]
        .into_iter()
        .enumerate()
    {
        if idx > 0 {
            assert!(m.serial_input_pending());
        }
        let n = if idx == 0 { 895 } else { 730 };
        assert_eq!(m.receive_serial(&wire[..n]), n);
        wire = &wire[n..];
        history_key(&mut m, col, row);
        run(&mut m, 2_000_000);
        match idx {
            0 | 2 | 4 => expect_cells(&m, 1, 1, b"Row 069"),
            1 => verify_page(&m, 45),
            3 => {
                assert_eq!(host_screen(&m).0, page);
                assert_eq!(history_row(&m, 24), edge);
            }
            _ => {}
        }
    }
    assert!(m.serial_input_pending());
    assert_eq!(m.receive_serial(wire), wire.len());
    run(&mut m, 16_000_000);
    assert_live_screen(&m, &normal);
    let expected = format!("\x1b[24;42R{}", "\x1b[24;36R".repeat(124));
    for machine in [&mut normal, &mut m] {
        let mut reports = [0; 2048];
        let n = machine.read_serial(&mut reports);
        assert_eq!(String::from_utf8_lossy(&reports[..n]), expected);
    }
    println!(
        "PASS frozen ring, deep exit and page swaps at {TEST_BAUD} baud, {} bytes",
        traffic.len()
    );
}
fn history_key(m: &mut Machine, col: u8, row: u8) {
    press(m, col, row);
    run(m, 5_000_000);
}
fn verify_page(m: &Machine, first: usize) {
    assert!(lcd(m).contains("F5 Live"), "{}", lcd(m));
    expect_cells(m, 1, 1, format!("Test row {first:02}").as_bytes());
}
fn history_navigation(mut m: Machine, mode: char) {
    let first = if mode == 'v' { 33 } else { 32 };
    let oldest = if mode == 'v' { 1 } else { 13 };
    let live = host_screen(&m);
    history_toggle(&mut m);
    verify_page(&m, first);
    history_key(&mut m, 5, 6);
    verify_page(&m, first - 1);
    history_key(&mut m, 7, 0);
    verify_page(&m, oldest);
    history_key(&mut m, 7, 1);
    verify_page(&m, first);
    let mut cleared = m.clone();
    for (action, prompt) in [(3, "Clear history"), (4, "stop recording")] {
        let mut pending = m.clone();
        history_key(&mut pending, 5, 6);
        let range = lcd(&pending)[280..].to_owned();
        let frozen = host_screen(&pending);
        fk(&mut pending, action);
        panel_has(&pending, prompt);
        key(&mut pending, 'x');
        panel_has(&pending, prompt);
        check_confirmation(&mut pending);
        for cancel in ['8', '!'] {
            let mut keep = pending.clone();
            local_key(&mut keep, cancel);
            verify_page(&keep, first - 1);
            assert_eq!(&lcd(&keep)[280..], range);
            assert_eq!(host_screen(&keep), frozen);
            history_key(&mut keep, 7, 0);
            verify_page(&keep, oldest);
            expect_output(&mut keep, b"");
        }
    }
    key(&mut cleared, 'c');
    panel_has(&cleared, "Clear history");
    key(&mut cleared, 'y');
    run(&mut cleared, 4_000_000);
    assert!(lcd(&cleared).contains("History cleared"));
    history_toggle(&mut cleared);
    verify_page(&cleared, first);
    key(&mut cleared, 'd');
    panel_has(&cleared, "stop recording");
    key(&mut cleared, 'y');
    run(&mut cleared, 4_000_000);
    assert!(lcd(&cleared).contains("History off"));
    history_toggle(&mut cleared);
    assert!(lcd(&cleared).contains("Enable history"));
    fk(&mut m, 4);
    key(&mut m, 'y');
    run(&mut m, 4_000_000);
    assert!(lcd(&m).contains("History off"));
    assert!(host_screen(&m) == live);
}
// Compare bytes actually strobed on the emulated Model 100 printer port.
fn printer_stream(fixed: Machine) {
    let mut base = fixed;
    connect(&mut base, 'a');
    base.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let mut m = base.clone();
    local_key(&mut m, '6');
    key(&mut m, 'p');
    key(&mut m, 'e');
    local_key(&mut m, '!');
    let mut slow = m.clone();
    let mut stream = String::new();
    let mut echo = String::new();
    for n in 1..=60 {
        stream.push_str(&format!("\x1b[7mLINE {n:02}\x1b[0m {TEST_BAUD} baud\r\n"));
        echo.push_str(&format!("LINE {n:02} {TEST_BAUD} baud\r\n"));
    }
    let pump = |m: &mut Machine, src: &[u8]| {
        let mut wire = src;
        let before = m.audit_counts();
        while !wire.is_empty() {
            let n = m.receive_serial(&wire[..wire.len().min(128)]);
            assert!(n > 0, "serial input stalled");
            wire = &wire[n..];
            run(m, 32 * 10240);
            if !wire.is_empty() {
                assert!(m.serial_input_pending())
            }
        }
        run(m, 18_000_000);
        assert_eq!(
            m.audit_counts(),
            (before.0 + src.len() as u64, before.1, before.2)
        );
    };
    m.printer(8000, 0);
    pump(&mut m, stream.as_bytes());
    assert_eq!(m.paper(), echo.as_bytes());
    slow.printer(30000, 0);
    pump(&mut slow, stream.as_bytes());
    assert_eq!(slow.peek_memory(0xfe27), b'!');
    assert_eq!(host_screen(&slow), host_screen(&m));
    let mut q = base;
    history_stream(&mut q, &[b'Q'; 700]);
    q.printer(65000, 0);
    local_key(&mut q, '6');
    key(&mut q, 'p');
    let (s, _, _) = FileImport::text_key('s').unwrap();
    q.set_key(s, true);
    run(&mut q, 120_000);
    q.release_keys();
    pump(&mut q, stream.as_bytes());
    assert!(lcd(&q).contains("Receive buffer full"));
    assert_eq!(host_screen(&q), host_screen(&m));
    println!("PASS slow echo and backlog cutoff");
}

fn printers(mut m: Machine) {
    connect(&mut m, 'v');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let page = |m: &mut Machine, k: char| {
        local_key(m, '6');
        key(m, 'p');
        assert!(lcd(m).contains("Printer"), "{}", lcd(m));
        key(m, k);
    };
    m.printer(0, 0);
    input(
        &mut m,
        b"FIRST\r\n   Hello \x1b[7mWORLD\x1b[0m   \x1b[24;77HLAST\x1b[4;9H",
    );
    let screen = host_screen(&m);
    assert!(m.paper().is_empty());
    let mut expected = b"FIRST\r\n   Hello WORLD\r\n".to_vec();
    expected.extend(b"\r\n".repeat(21));
    expected.extend([32; 76]);
    expected.extend(b"LAST\r\n");
    let mut print = m.clone();
    page(&mut print, 's');
    run(&mut print, 10_000_000);
    assert_eq!(print.paper(), expected);
    assert!(lcd(&print).contains("Sent to printer"));
    assert_eq!(host_screen(&print), screen);
    expect_output(&mut print, b"");
    let quiet = m.clone();
    page(&mut m, 'e');
    local_key(&mut m, '6');
    panel_has(&m, "Printer");
    local_key(&mut m, '!');
    input(&mut m, b"ABC\x1b[31mred\x1b[0m\r\nmore\n");
    assert_eq!(m.paper(), b"ABCred\r\nmore\r\n");
    // Keep the printer out of F7 even if echo is active.
    let mut binary = m.clone();
    let co = bin_data(1);
    download(&mut binary, "RAM:PRT.CO", &co);
    assert_eq!(binary.paper(), m.paper());
    input(&mut binary, b"Z");
    assert_eq!(binary.paper(), b"ABCred\r\nmore\r\nZ");
    let mut ansi = m.clone();
    local_key(&mut ansi, '6');
    key(&mut ansi, 't');
    key(&mut ansi, 'a');
    ansi.printer(0, 0);
    input(
        &mut ansi,
        b"\x1b[1;80HX\x1b[2;1H\xda\xc4\xbf\xb3\xdb\x1b[6n",
    );
    expect_output(&mut ansi, b"\x1b[2;6R");
    assert_eq!(ansi.paper(), b"X+-+|#");
    input(&mut ansi, b"\x1b[1J");
    assert_eq!(ansi.paper(), b"X+-+|#");
    peer(&mut ansi, b"\x1b[6n", b"\x1b[2;6R");
    let mut delayed = quiet.clone();
    delayed.printer(6000, 0);
    page(&mut delayed, 's');
    run(&mut delayed, 10_000_000);
    assert_eq!(delayed.paper(), expected);
    assert_eq!(host_screen(&delayed), screen);
    let mut offline = quiet.clone();
    offline.printer(0, u128::MAX);
    page(&mut offline, 's');
    run(&mut offline, 16_000_000);
    assert!(
        lcd(&offline).contains("Printer not ready"),
        "{}",
        lcd(&offline)
    );
    assert_eq!(host_screen(&offline), screen);
    assert!(offline.paper().is_empty());
    peer(&mut offline, b"\x1b[6n", b"\x1b[4;9R");
    let mut cancel = quiet.clone();
    cancel.printer(100_000, 0);
    local_key(&mut cancel, '6');
    key(&mut cancel, 'p');
    let (skey, _, _) = FileImport::text_key('s').unwrap();
    cancel.set_key(skey, true);
    run(&mut cancel, 120_000);
    cancel.release_keys();
    run(&mut cancel, 1_000_000);
    local_key(&mut cancel, '!');
    assert!(lcd(&cancel).contains("Cancelled"), "{}", lcd(&cancel));
    assert!(!cancel.paper().is_empty() && cancel.paper().len() < expected.len());
    assert!(expected.starts_with(cancel.paper()));
    assert_eq!(host_screen(&cancel), screen);
    let mut h = quiet.clone();
    page(&mut h, 'h');
    assert!(lcd(&h).contains("History off"));
    local_key(&mut h, '!');
    input(&mut h, b"\x1b[2J\x1b[H");
    history_toggle(&mut h);
    key(&mut h, '4');
    run(&mut h, 4_000_000);
    let text = (0..58)
        .map(|i| format!("Print row {i:02}\r\n"))
        .collect::<String>()
        + "TAIL";
    history_stream(&mut h, text.as_bytes());
    let before = host_screen(&h);
    page(&mut h, 'h');
    run(&mut h, 12_000_000);
    let want = (16..58)
        .map(|i| format!("Print row {i:02}\r\n"))
        .collect::<String>()
        + "TAIL\r\n";
    assert_eq!(h.paper(), want.as_bytes());
    assert_eq!(host_screen(&h), before);
    history_toggle(&mut h);
    assert!(lcd(&h).contains("F5 Live"));
    history_toggle(&mut h);
    assert_eq!(host_screen(&h), before);
    assert!(image(&h, 0) == image(&m, 0));
    let mut flow = quiet.clone();
    flow.printer(12_000, 0);
    local_key(&mut flow, '6');
    key(&mut flow, 'p');
    flow.set_key(skey, true);
    run(&mut flow, 120_000);
    flow.release_keys();
    let data = b"live\x1b[6n";
    assert_eq!(flow.receive_serial(data), data.len());
    run(&mut flow, 10_000_000);
    assert_eq!(flow.paper(), expected);
    expect_output(&mut flow, b"\x1b[4;13R");
    expect_cells(&flow, 4, 9, b"live");
    let mut stalled = m.clone();
    stalled.printer(0, u128::MAX);
    input(&mut stalled, b"Q\x1b[6n");
    expect_output(&mut stalled, b"\x1b[6;6R");
    assert!(stalled.paper().is_empty());
    assert_eq!(stalled.peek_memory(0xfe27), b'!');
    local_key(&mut stalled, '6');
    fk(&mut stalled, 1);
    fk(&mut stalled, 8);
    assert_eq!(stalled.peek_memory(0xfe27), b'!');
    key(&mut stalled, 'p');
    assert!(lcd(&stalled).contains("Echo stopped"));
    let mut pet = m.clone();
    pet.printer(0, 0);
    local_key(&mut pet, '6');
    key(&mut pet, 't');
    key(&mut pet, 'p');
    input(&mut pet, b"\x93\x0eABC\rDEF");
    assert_eq!(pet.paper(), b"abc\r\ndef");
    pet.printer(0, 0);
    page(&mut pet, 's');
    run(&mut pet, 10_000_000);
    assert_eq!(
        pet.paper(),
        ("abc\r\ndef".to_string() + &"\r\n".repeat(24)).as_bytes()
    );
    page(&mut m, 'e');
    local_key(&mut m, '6');
    panel_has(&m, "Printer");
    local_key(&mut m, '!');
    input(&mut m, b"OFF");
    assert_eq!(m.paper(), b"ABCred\r\nmore\r\n");
    println!("PASS printer echo, CRT, history, busy, Esc, {TEST_BAUD} input and PETSCII");
}

// Split CRLF at the sector boundary, then cross the nine-sector cluster boundary.
fn ascii_files(mut base: Machine) {
    let disk = image(&base, 0).to_vec();
    base.dvi_mut().unwrap().mount(1, Some(disk)).unwrap();
    connect(&mut base, 'a');
    base.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    input(&mut base, b"ORIGINAL\x1b[7mSCREEN\x1b[0m");
    let screen = host_screen(&base);
    let previous = base.peek_memory(0xfac6);
    let done = |m: &mut Machine| {
        for _ in 0..80 {
            if lcd(m).contains("Transfer complete") {
                break;
            }
            run(m, 500_000);
        }
        run(m, 500_000);
    };
    let check = |m: &Machine, s: &str| {
        assert!(
            lcd(m).contains(s),
            "expected {s} {:?} {} {:?}",
            m.audit_counts(),
            lcd(m),
            m.registers()
        )
    };
    // F2 fills free RAM with its editing gap. Guard before opening
    let mut raw = vec![b'A'; 255];
    raw.extend_from_slice(b"\r\nB\rC\nD\0E\x7fF\x80\xff");
    raw.extend_from_slice(&[b'G'; 2800]);
    raw.push(26);
    let mut stored = vec![b'A'; 255];
    stored.extend_from_slice(b"\r\nB\r\nC\nDEF\x80\xff");
    stored.extend_from_slice(&[b'G'; 2800]);
    let mut wire = vec![b'A'; 255];
    wire.extend_from_slice(b"\rB\rC\nDEF\x80\xff");
    wire.extend_from_slice(&[b'G'; 2800]);
    for path in ["RAM:ASC.DO", "0:ASC.DO", "1:ASC"] {
        let mut m = base.clone();
        transfer(&mut m, 'r', path, 'a');
        check(&m, "Enter Save");
        let before = m.audit_counts();
        let mut rest = raw.as_slice();
        while !rest.is_empty() {
            let n = m.receive_serial(&rest[..rest.len().min(128)]);
            rest = &rest[n..];
            run(&mut m, 32 * 10240);
            if !rest.is_empty() {
                assert!(m.serial_input_pending());
            }
        }
        done(&mut m);
        assert_eq!(
            m.audit_counts(),
            (before.0 + raw.len() as u64, before.1, before.2)
        );
        check(&m, "Transfer complete");
        assert!(!lcd(&m).contains("Enter Save"));
        expect_output(&mut m, b"");
        assert_eq!(host_screen(&m), screen);
        assert_eq!(m.peek_memory(0xfac6), previous);
        if path.starts_with("RAM") {
            file(&m, b"ASC   DO", &[stored.as_slice(), &[26]].concat());
        }
        upload(&mut m.clone(), path, &stored);
        transfer(&mut m, 's', path, 'a');
        check(&m, "F2 Paced");
        let mut cancel = m.clone();
        press(&mut cancel, 6, 7);
        local_key(&mut cancel, '!');
        check(&cancel, "Cancelled");
        let mut out = [0; 4096];
        let n = cancel.read_serial(&mut out);
        assert!(n > 0 && n < wire.len());
        assert_eq!(&out[..n], &wire[..n]);
        press(&mut m, 6, 7);
        let mut n = 0;
        for _ in 0..48 {
            run(&mut m, 1_000_000);
            n += m.read_serial(&mut out[n..]);
        }
        assert_eq!(n, wire.len(), "{}", lcd(&m));
        assert_eq!(&out[..n], wire);
        check(&m, "Transfer complete");
        assert!(!lcd(&m).contains("Sending ASCII"));
        assert_eq!(host_screen(&m), screen);
        transfer(&mut m, 'r', path, 'a');
        check(&m, "File exists");
        expect_output(&mut m, b"");
        println!("PASS {TEST_BAUD} ASCII {path} filter, XMODEM readback, send, cancel and duplicate protection, bank {}",m.rex_bank());
    }
    let mut m = base.clone();
    transfer(&mut m, 'r', "SHORT", 'a');
    input(&mut m, b"one\rtwo\r");
    press(&mut m, 6, 7);
    run(&mut m, 2_000_000);
    file(&m, b"SHORT DO", b"one\r\ntwo\r\n\x1a");
    transfer(&mut m, 's', "SHORT", 'a');
    let mut fast = m.clone();
    press(&mut fast, 6, 7);
    expect_output(&mut fast, b"one\rtwo\r");
    let (p, _, _) = FileImport::text_key('p').unwrap();
    m.set_key(p, true);
    let mut payload = Vec::new();
    let mut ticks = Vec::new();
    let mut echoed = false;
    for i in 1..=1500 {
        run(&mut m, 1000);
        if i == 120 {
            m.release_keys();
        }
        let mut out = [0; 32];
        let n = m.read_serial(&mut out);
        if n > 0 {
            ticks.push(i * 1000);
        }
        payload.extend_from_slice(&out[..n]);
        if payload.len() == 4 && !echoed {
            assert_eq!(m.receive_serial(b"ECHO\x1b[6n"), 8);
            echoed = true;
        }
    }
    assert_eq!(ticks.len(), 8);
    assert!((200_000..300_000).contains(&(ticks[4] - ticks[3])));
    assert_eq!(&payload, b"one\rtwo\r");
    check(&m, "Transfer complete");
    assert_eq!(host_screen(&m), screen);
    peer(&mut m, b"\x1b[6n", b"\x1b[1;15R");
    for path in ["0:BAD.BA", "BAD.CO"] {
        transfer(&mut m, 'r', path, 'a');
        check(&m, "ASCII needs");
        expect_output(&mut m, b"");
    }
    for path in ["RAM:ABORT", "1:ABORT"] {
        let mut m = base.clone();
        transfer(&mut m, 'r', path, 'a');
        history_stream(&mut m, &[b'C'; 300]);
        local_key(&mut m, '!');
        check(&m, "Cancelled");
        expect_output(&mut m, b"");
        transfer(&mut m, 's', path, 'a');
        check(&m, "File not found");
        assert_eq!(m.peek_memory(0xfac6), previous);
        transfer(&mut m, 'r', path, 'a');
        input(&mut m, b"\x1a");
        done(&mut m);
        check(&m, "Transfer complete");
        transfer(&mut m, 's', path, 'a');
        press(&mut m, 6, 7);
        run(&mut m, 1_000_000);
        check(&m, "Transfer complete");
        assert!(!lcd(&m).contains("Sending ASCII"));
        expect_output(&mut m, b"");
    }
    let mut full = image(&base, 1).to_vec();
    for start in [96000, 96256, 96512] {
        for b in &mut full[start..start + 80] {
            if *b == 255 {
                *b = 0xc1;
            }
        }
    }
    base.dvi_mut()
        .unwrap()
        .mount(1, Some(full.clone()))
        .unwrap();
    transfer(&mut base, 'r', "1:NOROOM", 'a');
    input(&mut base, b"TEXT\x1a");
    check(&base, "Disk or directory full");
    assert_eq!(image(&base, 1), full);
    expect_output(&mut base, b"");
    println!(
        "PASS ASCII manual save, pacing, echo, type checks, discard, empty file and disk full"
    );
}

fn variant_stream(mut m: Machine) {
    connect(&mut m, 'v');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let mut reference = m.clone();
    let traffic = (1..=128)
        .map(|i| format!("LINE {i:03} abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKL\r\n"))
        .collect::<String>();
    history_stream(&mut reference, traffic.as_bytes());
    let mut wire = traffic.as_bytes();
    // Stage a target in each menu and cancel while receiving at line rate.
    let before = m.audit_counts();
    for n in [6, 1, 3, 4, 4, 8, 6, 3, 3, 4, 4, 8, 8, 0, 0] {
        let count = wire.len().min(m.serial_input_space());
        assert_eq!(m.receive_serial(&wire[..count]), count);
        wire = &wire[count..];
        if n == 0 {
            grph(&mut m);
        } else {
            fk(&mut m, n);
        }
        assert!(m.serial_input_pending());
    }
    for _ in 0..1000 {
        if wire.is_empty() {
            break;
        }
        let n = m.receive_serial(wire);
        wire = &wire[n..];
        run(&mut m, 100_000);
    }
    assert!(wire.is_empty());
    run(&mut m, 16_000_000);
    assert_eq!(
        m.audit_counts(),
        (before.0 + traffic.len() as u64, before.1, before.2)
    );
    assert_eq!(host_screen(&m), host_screen(&reference));
    expect_output(&mut m, b"");
    panel_has(&m, "VT100");
    println!(
        "PASS {} live bytes through Mode, Dial and GRPH",
        traffic.len()
    );
}

// The LCD character mirror alone cannot distinguish a selection.
// Check every inverse bit, including separators, labels and command rows.
fn picker(m: &Machine, title: &str, target: &str) {
    let text = lcd(m);
    assert_eq!(&text[..40], format!("{title:^40}"), "{text}");
    assert_eq!(text[80..120].trim(), "F1 ANSI-BBS         F2 DUMB");
    assert_eq!(text[120..160].trim(), "F3 VT100/VT52       F4 PET GRPH/MIX");
    let is_mode = title == "TERMINAL MODE";
    let format = if is_mode { &text[200..240] } else { &text[40..80] };
    let editable = is_mode && !target.starts_with("PET");
    for label in ["F6", "F7"] {
        assert_eq!(format.contains(label), editable, "{text}");
    }
    assert!(format.contains("Encoding ") && format.contains("Width "), "{text}");
    if is_mode {
        assert!(text[160..200].starts_with(" F5 Flow "), "{text}");
        assert!(text[280..].contains("F8 Back"));
    }
    let name = target.strip_prefix("PET ").unwrap_or(target);
    let start = 80 + text[80..160].find(name).unwrap();
    check_inverse(m, start..start + name.len());
}

fn check_inverse(m: &Machine, selected: std::ops::Range<usize>) {
    for cell in 0..320 {
        let bits = m.peek_memory(0xfb3a + (cell / 8) as u16);
        let active = bits & (128 >> (cell % 8)) != 0;
        assert_eq!(active, selected.contains(&cell), "cell {cell}, expected {selected:?} {}", lcd(m));
    }
}

fn picker_frame(m: &Machine, name: &str) {
    if let Some(dir) = env::var_os("TERM_PICKER_FRAMES") {
        fs::write(Path::new(&dir).join(name), m.lcd_frame()).unwrap();
    }
}

fn variants(mut m: Machine) {
    for mode in ['a', 's', 'v', 't', 'p'] {
        let mut guest = m.clone();
        connect(&mut guest, mode);
        let enc = |g: &Machine| g.peek_memory(0xfd34);
        let mut expected = enc(&guest);
        press(&mut guest, 8, 3);
        assert_eq!(enc(&guest), expected);
        let before = guest.dvi().unwrap().text().to_vec();
        for _ in 0..4 {
            guest.set_key(MatrixKey::new(8, 1).unwrap(), true);
            guest.set_key(MatrixKey::new(8, 3).unwrap(), true);
            run(&mut guest, 2_000_000);
            if mode != 'p' {
                expected = (expected + 1) & 3;
                panel_has(&guest, ["CP437", "ASCII", "M100", "UTF-8"][expected as usize]);
            }
            assert_eq!(enc(&guest), expected, "{mode} held CTRL+CODE");
            guest.release_keys();
            run(&mut guest, 500_000);
            assert_eq!(enc(&guest), expected);
        }
        assert_eq!(guest.dvi().unwrap().text(), before);
        expect_output(&mut guest, b"");
    }
    println!("PASS CTRL+CODE cycles once per press, PET fixed, screen and TX unchanged");
    connect(&mut m, 'a');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let enter = |m: &mut Machine| {
        press(m, 6, 7);
        run(m, 3_000_000);
    };
    input(&mut m, b"KEEP");
    let mut dial = m.clone();
    for (guest, k, title) in [
        (&mut m, 1, "TERMINAL MODE"),
        (&mut dial, 6, "DIAL CONNECTION"),
    ] {
        fk(guest, 6);
        fk(guest, k);
        picker(guest, title, "ANSI-BBS");
        panel_has(guest, "Encoding CP437");
        assert!(!lcd(guest).contains("DVI clears"));
        if k == 1 {
            panel_has(guest, "F5 Flow Off");
            let mut settings = guest.clone();
            for n in [3, 5, 5, 6, 6] {
                fk(&mut settings, n);
            }
            panel_has(&settings, "F5 Flow RTS/CTS");
            panel_has(&settings, "F6 Encoding UTF-8");
            panel_has(&settings, "F7 Width 80");
            picker_frame(&settings, "utf8.raw");
            fk(&mut settings, 4);
            picker_frame(&settings, "pet.raw");
            let fixed = lcd(&settings);
            assert!(fixed.contains("Encoding PET") && fixed.contains("Width 40"));
            assert!(!fixed.contains("F6") && !fixed.contains("F7"));
            for n in [6, 7] {
                fk(&mut settings, n);
                assert_eq!(lcd(&settings), fixed);
            }
            fk(guest, 7);
            panel_has(guest, "DVI clears");
            panel_has(guest, "Width 40");
            assert!(!lcd(guest).contains("History restarts"));
            fk(guest, 7);
            assert!(!lcd(guest).contains("DVI clears"));
        }
        if k == 6 {
            disk_type(guest, "ATDT Host:23");
        }
        for (n, target) in [
            (3, "VT100"),
            (3, "VT52"),
            (3, "VT100"),
            (4, "PET GRPH"),
            (4, "PET MIX"),
            (4, "PET GRPH"),
            (2, "DUMB"),
            (1, "ANSI-BBS"),
            (3, "VT100"),
            (3, "VT52"),
        ] {
            fk(guest, n);
            picker(guest, title, target);
            assert_eq!(lcd(guest).contains("DVI clears"), target.starts_with("PET"));
            if target.starts_with("PET") {
                panel_has(guest, "Width 40");
                panel_has(guest, "PET ");
            }
            if k == 6 {
                panel_has(guest, "ATDT Host:23");
            }
            expect_output(guest, b"");
        }
        let mut back = guest.clone();
        fk(&mut back, 8);
        panel_has(&back, "Local menu");
        panel_has(&back, &terminal_header());
        check_inverse(&back, 0..0);
        fk(&mut back, 8);
        peer(&mut back, b"\x1b[6n", b"\x1b[1;5R");
        // Staging VT52 leaves the ANSI parser and CP437 renderer active.
        peer(guest, b"\xb2\x1b[6n", b"\x1b[1;6R");
        enter(guest);
        expect_output(guest, if k == 6 { b"ATDT Host:23\r" } else { b"" });
        panel_has(guest, &terminal_header());
        check_inverse(guest, 0..0);
        panel_has(guest, "VT52");
        expect_cells(guest, 1, 1, b"KEEP\x8c");
        peer(guest, b"\x1bZ", b"\x1b/Z");
        press(guest, 5, 6);
        expect_output(guest, b"\x1bA");
    }
    let screen = host_screen(&m);
    m.set_key(MatrixKey::new(8, 1).unwrap(), true);
    m.set_key(MatrixKey::new(8, 2).unwrap(), true);
    run(&mut m, 5_000_000);
    m.release_keys();
    run(&mut m, 2_000_000);
    panel_has(&m, "VT100");
    expect_output(&mut m, b"");
    assert_eq!(host_screen(&m), screen);
    peer(&mut m, b"\x1b[c", b"\x1b[?1;0c");
    press(&mut m, 5, 6);
    expect_output(&mut m, b"\x1b[A");
    // Host switches are temporary. GRPH follows the active decoder.
    peer(&mut m, b"\x1b[?2l\x1bZ", b"\x1b/Z");
    restart(&mut m, 'v');
    panel_has(&m, "VT100");
    peer(&mut m, b"\x1b[?2l\x1bZ", b"\x1b/Z");
    grph(&mut m);
    panel_has(&m, "VT100");
    fk(&mut m, 6);
    fk(&mut m, 1);
    grph(&mut m);
    picker(&m, "TERMINAL MODE", "VT100");
    // A remote DEC switch changes the live decoder but leaves the picker
    // alone. Escape must reveal the current header, not a saved snapshot.
    let mut host = m.clone();
    peer(&mut host, b"\x1b[?2l\x1bZ", b"\x1b/Z");
    picker(&host, "TERMINAL MODE", "VT100");
    local_key(&mut host, '!');
    panel_has(&host, &format!("{} VT52", terminal_header()));
    check_inverse(&host, 0..0);
    fk(&mut m, 3);
    picker(&m, "TERMINAL MODE", "VT52");
    if let Some(dir) = env::var_os("TERM_PICKER_FRAMES") {
        fs::write(Path::new(&dir).join("mode.raw"), m.lcd_frame()).unwrap();
    }
    local_key(&mut m, '!');
    peer(&mut m, b"\x1b[c", b"\x1b[?1;0c");
    input(&mut m, b"\x1b[");
    grph(&mut m);
    peer(&mut m, b"\x1bZ", b"\x1b/Z");
    fk(&mut m, 8);
    fk(&mut m, 8);
    panel_has(&m, "VT52");
    input(&mut m, b"\x1b<");
    panel_has(&m, "VT100");
    fk(&mut m, 6);
    fk(&mut m, 6);
    picker(&m, "DIAL CONNECTION", "VT100");
    fk(&mut m, 3);
    picker(&m, "DIAL CONNECTION", "VT52");
    local_key(&mut m, '!');
    panel_has(&m, &format!("{} VT100", terminal_header()));
    peer(&mut m, b"\x1b[c", b"\x1b[?1;0c");
    let mut pet = m.clone();
    for n in [6, 1, 4, 4] {
        fk(&mut pet, n);
    }
    assert_eq!(pet.dvi().unwrap().columns(), 80);
    enter(&mut pet);
    assert_eq!(pet.dvi().unwrap().columns(), 40);
    panel_has(&pet, "PETSCII MIX");
    disk_line(&mut pet, "aA");
    expect_output(&mut pet, b"A\xc1\r");
    for n in [6, 1, 4] {
        fk(&mut pet, n);
    }
    picker(&pet, "TERMINAL MODE", "PET GRPH");
    enter(&mut pet);
    panel_has(&pet, "PETSCII GRPH");
    history_toggle(&mut m);
    key(&mut m, '4');
    run(&mut m, 5_000_000);
    let before = host_screen(&m);
    grph(&mut m);
    panel_has(&m, "VT52");
    history_allocation(&m, 4096);
    assert_eq!(host_screen(&m), before);
    history_toggle(&mut m);
    grph(&mut m);
    history_toggle(&mut m);
    peer(&mut m, b"\x1bZ", b"\x1b/Z");
    println!(
        "PASS Mode/Dial variants, GRPH, DEC preference and history bank {}",
        m.rex_bank()
    );
}

fn address_book(mut m: Machine) {
    connect(&mut m, 'a');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let open = |m: &mut Machine| {
        for n in [6, 6, 5] {
            fk(m, n);
        }
    };
    // The preview follows the highlighted record, independently of
    // live CP437 and the command staged in Dial. Book borrows the
    // notice storage and must restore it on cancel or selection.
    let mut preview = m.clone();
    download(&mut preview, "RAM:DIAL.DO",
        b"PREFIX=\"C\"\rTERM=1A\rSTAT=68N1D\rEnterprise,enterprisebbs.ddns.net:1701,5\rRetroCampus,bbs.retrocampus.com:23,4\rSDF,sdf.org:23,2U\rLocal BBS,5551234,0C");
    open(&mut preview);
    for _ in 0..2 {
        history_key(&mut preview, 5, 7);
    }
    panel_has(&preview, "VT100    UTF-8");
    panel_has(&preview, "sdf.org:23");
    picker_frame(&preview, "book.raw");
    history_key(&mut preview, 6, 7);
    picker(&preview, "DIAL CONNECTION", "VT100");
    panel_has(&preview, "Encoding UTF-8");
    panel_has(&preview, "Csdf.org:23");
    picker_frame(&preview, "staged.raw");
    let staged = lcd(&preview);
    for n in [6, 7] {
        fk(&mut preview, n);
        assert_eq!(lcd(&preview), staged);
    }
    fk(&mut preview, 5);
    panel_has(&preview, "PETSCII MIX");
    fk(&mut preview, 8);
    assert_eq!(lcd(&preview), staged);
    assert_eq!(preview.peek_memory(0xfd34), 0);
    expect_output(&mut preview, b"");
    println!("PASS per-host encoding in Book and Dial, cancel preserves draft and live encoding");
    let mut missing = m.clone();
    open(&mut missing);
    panel_has(&missing, "Create RAM:DIAL.DO");
    panel_has(&missing, "Esc Close");
    fk(&mut missing, 8);
    picker(&missing, "DIAL CONNECTION", "ANSI-BBS");
    let mut invalid = m.clone();
    download(&mut invalid, "RAM:DIAL.DO", b"PREFIX=\"X\"Y\"\rBad,h,0");
    open(&mut invalid);
    panel_has(&invalid, "Check RAM:DIAL.DO");
    fk(&mut invalid, 8);
    expect_output(&mut invalid, b"");
    // A literal space, an oversized command, duplicate names, embedded
    // commas, mixed line endings, a full second column and no final CR.
    let mut limits = m.clone();
    let entries = format!(
        "PREFIX=\"ATDT \"\r{}\nTooLong,{},0C\rMissing,h,0\rBad,h,1Z\rPet,h,4U\rSame,{},0U\rSame,{},1M\nDec,Host,2A\rLegacy,Host,3C\rGraphics,Host,4\rMixed,Host,5",
        "X".repeat(300), "a".repeat(76), "b".repeat(74), "c".repeat(75)
    );
    download(&mut limits, "RAM:DIAL.DO", entries.as_bytes());
    open(&mut limits);
    let check_slot = |guest: &Machine, slot: usize| {
        let start = (slot % 5) * 40 + (slot / 5) * 20;
        check_inverse(guest, start..start + 20);
    };
    for (i, mode) in ["ANSI-BBS", "DUMB", "VT100", "VT52", "PET GRPH", "PET MIX"]
        .iter()
        .enumerate()
    {
        check_slot(&limits, i);
        let expected = ["ANSI-BBS UTF-8", "DUMB     M100", "VT100    ASCII",
                        "VT52     CP437", "PETSCII GRPH", "PETSCII MIX"][i];
        assert_eq!(lcd(&limits)[240..254].trim_end(), expected);
        panel_has(&limits, "Bad lines");
        panel_has(&limits, "Page 01/01");
        let mut selected = limits.clone();
        history_key(&mut selected, 6, 7);
        picker(&selected, "DIAL CONNECTION", mode);
        let encoding = ["UTF-8", "M100", "ASCII", "CP437", "PET", "PET"][i];
        assert!(lcd(&selected)[40..80].contains(encoding));
        if i < 4 {
            let mut applied = selected.clone();
            history_key(&mut applied, 6, 7);
            assert_eq!(applied.peek_memory(0xfd34), [3,2,1,0][i]);
        }
        if i < 2 {
            let cmd = format!(
                "ATDT {}",
                if i == 0 {
                    "b".repeat(74)
                } else {
                    "c".repeat(75)
                }
            );
            panel_has(&selected, &cmd);
            history_key(&mut selected, 6, 7);
            expect_output(&mut selected, format!("{cmd}\r").as_bytes());
        }
        if i == 4 {
            for _ in 0..4 {
                history_key(&mut limits, 5, 6);
            }
            history_key(&mut limits, 5, 5);
        } else {
            history_key(&mut limits, 5, 7);
        }
    }
    check_slot(&limits, 5);
    // Settings-like names remain ordinary entries. Check the maximum
    // prefix and full 80-byte command, then the 100-byte record limit.
    for (prefix, host, n) in [("12345678", "TERM=Test", 72), ("", "STAT=01234567890", 80)] {
        let mut limit = m.clone();
        let dest = "X".repeat(n);
        let book = format!("PREFIX=\"{prefix}\"\r{host},{dest},1U");
        download(&mut limit, "RAM:DIAL.DO", book.as_bytes());
        open(&mut limit);
        panel_has(&limit, host);
        history_key(&mut limit, 6, 7);
        history_key(&mut limit, 6, 7);
        expect_output(&mut limit, format!("{prefix}{dest}\r").as_bytes());
        assert_eq!(limit.peek_memory(0xfd34), 3);
    }
    let mut empty_prefix = m.clone();
    download(
        &mut empty_prefix,
        "RAM:DIAL.DO",
        b"PREFIX=\"\"\rOne,ATD123,0C",
    );
    open(&mut empty_prefix);
    history_key(&mut empty_prefix, 6, 7);
    history_key(&mut empty_prefix, 6, 7);
    expect_output(&mut empty_prefix, b"ATD123\r");
    let mut data = String::from("PREFIX=\"C\"\r\nBad\r\nRetroCampus,retro:23,4\r\nEnterprise,enterprisebbs.ddns.net:1701,5\r\n");
    for i in 2..11 {
        data.push_str(&format!("Name{i},Host{i}:23,{}\r\n", ["0C","1A","2U","3M","4","5"][i % 6]));
    }
    data.push_str("Office,9,5551234,2U");
    download(&mut m, "RAM:DIAL.DO", data.as_bytes());
    let mut page = m.clone();
    open(&mut page);
    let (left, right, up, down) = (4, 5, 6, 7);
    for (row, slot) in [
        (up, 0), (left, 0), (right, 5), (up, 5), (down, 6), (left, 1),
        (down, 2), (down, 3), (down, 4), (down, 4), (right, 9), (down, 9),
        (right, 1), (down, 1), (right, 1),
    ] {
        history_key(&mut page, 5, row);
        check_slot(&page, slot);
    }
    panel_has(&page, "Page 02/02");
    panel_has(&page, "9,5551234");
    assert!(!lcd(&page).contains("Name9"));
    history_key(&mut page, 5, left);
    check_slot(&page, 6);
    panel_has(&page, "Page 01/02");
    history_key(&mut page, 5, left);
    check_slot(&page, 1);
    panel_has(&page, "enterprisebbs.ddns.net:1701");
    let mut draft = m.clone();
    for n in [6, 6, 3, 3] {
        fk(&mut draft, n);
    }
    let cmd = "ATDTsome-long-host-name-for-testing.example.net:6400";
    panel_has(&draft, "Command or F5 for Book");
    key(&mut draft, 'a');
    assert!(!lcd(&draft).contains("Command or F5 for Book"));
    history_key(&mut draft, 6, 1);
    panel_has(&draft, "Command or F5 for Book");
    disk_type(&mut draft, cmd);
    assert!(!lcd(&draft).contains("Command or F5 for Book"));
    panel_has(&draft, "F5 Book");
    fk(&mut draft, 5);
    history_key(&mut draft, 5, 7);
    let mut close = draft.clone();
    local_key(&mut close, '!');
    panel_has(&close, "F8 Exit");
    check_inverse(&close, 0..0);
    expect_output(&mut close, b"");
    fk(&mut draft, 8);
    panel_has(&draft, cmd);
    picker(&draft, "DIAL CONNECTION", "VT52");
    expect_output(&mut draft, b"");
    history_key(&mut draft, 6, 7);
    expect_output(&mut draft, format!("{cmd}\r").as_bytes());
    // Dial from a populated DUMB history into PET MIX. Only Enter
    // commits a width change. Cancel and same-width calls keep the rows.
    let mut recording = m.clone();
    for k in ['6', 't', 's'] {
        local_key(&mut recording, k);
    }
    panel_has(&recording, "DUMB");
    fk(&mut recording, 5);
    fk(&mut recording, 2);
    run(&mut recording, 5_000_000);
    history_stream(&mut recording, &b"OLD\r\n".repeat(32));
    let count = recording.peek_memory(H_COUNT);
    assert!(count > 0);
    open(&mut recording);
    history_key(&mut recording, 5, 7);
    history_key(&mut recording, 6, 7);
    picker(&recording, "DIAL CONNECTION", "PET MIX");
    panel_has(&recording, "History restarts. DVI clears.");
    picker_frame(&recording, "restart.raw");
    expect_output(&mut recording, b"");
    let mut cancel = recording.clone();
    local_key(&mut cancel, '!');
    assert_eq!(cancel.peek_memory(H_COUNT), count);
    expect_output(&mut cancel, b"");
    let mut wide = recording.clone();
    fk(&mut wide, 2);
    assert!(!lcd(&wide).contains("History restarts"));
    history_key(&mut wide, 6, 7);
    expect_output(&mut wide, b"Centerprisebbs.ddns.net:1701\r");
    assert_eq!(wide.peek_memory(H_COUNT), count);
    history_key(&mut recording, 6, 7);
    expect_output(&mut recording, b"Centerprisebbs.ddns.net:1701\r");
    panel_has(&recording, "PETSCII MIX");
    assert_eq!(recording.dvi().unwrap().columns(), 40);
    assert_eq!(recording.peek_memory(H_COUNT), 0);
    history_allocation(&recording, 4096);
    history_stream(&mut recording, &b"NEW\r".repeat(36));
    assert!(recording.peek_memory(H_COUNT) > 0);
    let live = host_screen(&recording);
    history_toggle(&mut recording);
    history_key(&mut recording, 7, 0);
    assert!(crt(&recording).starts_with("new"));
    history_toggle(&mut recording);
    assert_eq!(host_screen(&recording), live);
    history_allocation(&recording, 4096);
    let mut stage = m.clone();
    open(&mut stage);
    panel_has(&stage, "Page 01/02");
    panel_has(&stage, "Bad lines");
    panel_has(&stage, "PETSCII GRPH");
    history_key(&mut stage, 5, 7);
    panel_has(&stage, "enterprisebbs.ddns.net:1701");
    panel_has(&stage, "PETSCII MIX");
    press(&mut stage, 6, 7);
    run(&mut stage, 2_000_000);
    picker(&stage, "DIAL CONNECTION", "PET MIX");
    panel_has(&stage, "Centerprisebbs.ddns.net:1701");
    if let Some(dir) = env::var_os("TERM_PICKER_FRAMES") {
        fs::write(Path::new(&dir).join("dial.raw"), stage.lcd_frame()).unwrap();
    }
    expect_output(&mut stage, b"");
    press(&mut stage, 6, 7);
    run(&mut stage, 4_000_000);
    expect_output(&mut stage, b"Centerprisebbs.ddns.net:1701\r");
    panel_has(&stage, "PETSCII MIX");
    let mut live = m.clone();
    let traffic = (1..=128)
        .map(|i| format!("LINE {i:03} abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKL\r\n"))
        .collect::<String>();
    let mut reference = m.clone();
    history_stream(&mut reference, traffic.as_bytes());
    let mut wire = traffic.as_bytes();
    let before = live.audit_counts();
    for n in [6, 6, 5, 9, 12, 10, 11, 8, 5, 9, 12, 10, 0] {
        let count = wire.len().min(live.serial_input_space());
        assert_eq!(live.receive_serial(&wire[..count]), count);
        wire = &wire[count..];
        match n {
            9 => history_key(&mut live, 5, 7),
            10 | 12 => history_key(&mut live, 5, 5),
            11 => history_key(&mut live, 5, 4),
            0 => history_key(&mut live, 6, 7),
            _ => fk(&mut live, n),
        }
        assert!(live.serial_input_pending());
        if n == 10 {
            assert_ne!(host_screen(&live), host_screen(&m));
            panel_has(&live, "9,5551234");
        }
    }
    for _ in 0..1000 {
        if wire.is_empty() {
            break;
        }
        let n = live.receive_serial(wire);
        wire = &wire[n..];
        run(&mut live, 100_000);
    }
    assert!(wire.is_empty());
    run(&mut live, 16_000_000);
    picker(&live, "DIAL CONNECTION", "VT100");
    panel_has(&live, "C9,5551234");
    assert_eq!(
        live.audit_counts(),
        (before.0 + traffic.len() as u64, before.1, before.2)
    );
    assert_eq!(host_screen(&live), host_screen(&reference));
    expect_output(&mut live, b"");
    file(&live, b"DIAL  DO", &[data.as_bytes(), &[26]].concat());
    println!(
        "PASS address book at {TEST_BAUD} baud, {} live bytes, bank {}",
        traffic.len(),
        live.rex_bank()
    );
}

fn dial_ascii(mut m: Machine) {
    connect(&mut m, 'p');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    grph(&mut m);
    for n in [6, 6] {
        fk(&mut m, n);
    }
    picker(&m, "DIAL CONNECTION", "PET MIX");
    let mut shift = m.clone();
    input(&mut shift, b"\x8e");
    picker(&shift, "DIAL CONNECTION", "PET MIX");
    fk(&mut shift, 8);
    panel_has(&shift, "PETSCII GRPH");
    check_inverse(&shift, 0..0);
    let mut staged = m.clone();
    disk_type(&mut staged, "Cexample.net:6400");
    fk(&mut staged, 4);
    picker(&staged, "DIAL CONNECTION", "PET GRPH");
    assert_eq!(staged.dvi().unwrap().columns(), 40);
    panel_has(&staged, "Cexample.net:6400");
    expect_output(&mut staged, b"");
    press(&mut staged, 6, 7);
    run(&mut staged, 2_000_000);
    expect_output(&mut staged, b"Cexample.net:6400\r");
    panel_has(&staged, "PETSCII GRPH");
    let mut long = m.clone();
    let mut over = m.clone();
    disk_line(&mut over, &"a".repeat(81));
    panel_has(&over, "80 byte limit");
    picker(&over, "DIAL CONNECTION", "PET MIX");
    assert_eq!(&lcd(&over)[200..280], "a".repeat(80));
    expect_output(&mut over, b"");
    let mut live = m.clone();
    disk_type(&mut live, "Cexample.net:6400");
    history_stream(&mut live, &b"test1234\r".repeat(60));
    panel_has(&live, "Cexample.net:6400");
    expect_output(&mut live, b"");
    let mut cancelled = m.clone();
    fk(&mut cancelled, 4);
    disk_type(&mut cancelled, "ignore");
    local_key(&mut cancelled, '!');
    panel_has(&cancelled, "F8 Exit");
    panel_has(&cancelled, "PETSCII MIX");
    expect_output(&mut cancelled, b"");
    disk_type(&mut m, "Cexample.net:6400");
    panel_has(&m, "Cexample.net:6400");
    expect_output(&mut m, b"");
    press(&mut m, 6, 7);
    run(&mut m, 2_000_000);
    expect_output(&mut m, b"Cexample.net:6400\r");
    panel_has(&m, "PETSCII MIX");
    disk_line(&mut m, "aA");
    expect_output(&mut m, b"A\xc1\r");
    let command = "ATDTexample-long-host-name-for-testing.example.net:6400";
    disk_type(&mut long, command);
    fk(&mut long, 3);
    panel_has(&long, command);
    press(&mut long, 6, 7);
    run(&mut long, 4_000_000);
    expect_output(&mut long, format!("{command}\r").as_bytes());
    panel_has(&long, "VT100");
    assert_eq!(long.dvi().unwrap().columns(), 80);
    for n in [6, 6, 4] {
        fk(&mut long, n);
    }
    picker(&long, "DIAL CONNECTION", "PET GRPH");
    fk(&mut long, 4);
    picker(&long, "DIAL CONNECTION", "PET MIX");
    disk_line(&mut long, "Cexample.net:6400");
    run(&mut long, 3_000_000);
    expect_output(&mut long, b"Cexample.net:6400\r");
    assert_eq!(long.dvi().unwrap().columns(), 40);
    panel_has(&long, "PETSCII MIX");
    disk_line(&mut long, "aA");
    expect_output(&mut long, b"A\xc1\r");
    for n in [5, 1] {
        fk(&mut long, n);
    }
    run(&mut long, 4_000_000);
    for n in [6, 6, 1] {
        fk(&mut long, n);
    }
    disk_line(&mut long, "ATDTtest");
    run(&mut long, 3_000_000);
    expect_output(&mut long, b"ATDTtest\r");
    panel_has(&long, "ANSI-BBS");
    assert_eq!(long.dvi().unwrap().columns(), 80);
    history_allocation(&long, 2300);
    println!(
        "PASS DUMB Dial PETSCII, case, target, long command, history restart, bank {}",
        long.rex_bank()
    );
}

fn grph(m: &mut Machine) {
    m.set_key(MatrixKey::new(8, 1).unwrap(), true);
    press(m, 8, 2);
    m.release_keys();
    run(m, 5_000_000);
}

fn pet_grph(mut base: Machine) {
    connect(&mut base, 'p');
    base.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    panel_has(&base, "PETSCII GRPH");
    let mut recording = base.clone();
    history_toggle(&mut recording);
    fk(&mut recording, 2);
    run(&mut recording, 4_000_000);
    history_allocation(&recording, 4096);

    // The two public Enterprise BBS greetings captured on port 1701
    // differ by a five-byte modem line. Neither sends a charset shift.
    for modem in [&b""[..], b"ATAO\r"] {
        let greeting = &b"\n\nwARPING INTO ORBIT.\n\n READY TO BEAM UP? \n \n \n\n       \n\n\n\n\n\n\n\n\n\n \n \n\n\n"[..];
        let wire = [greeting, modem, b"hit del/bksp key to beam up"].concat();
        assert_eq!(wire.len(), 98 + modem.len());
        let mut reference = base.clone();
        input(&mut reference, b"\x0e");
        history_stream(&mut reference, &wire);
        assert!(
            host_screen(&reference)
                .0
                .windows(27)
                .any(|w| w == b"HIT DEL/BKSP KEY TO BEAM UP")
        );
        let mut direct = base.clone();
        history_stream(&mut direct, &wire);
        let graphics = host_screen(&direct);
        assert_ne!(graphics.0, host_screen(&reference).0);
        grph(&mut direct);
        panel_has(&direct, "PETSCII MIX");
        assert_eq!(host_screen(&direct), graphics);
        input(&mut direct, b"\rhit");
        assert!(host_screen(&direct).0.windows(3).any(|w| w == b"HIT"));
        expect_output(&mut direct, b"");
        history_allocation(&direct, 0);

        let mut m = recording.clone();
        let (reads, lost, full) = m.audit_counts();
        history_stream(&mut m, &wire);
        assert_eq!(m.audit_counts(), (reads + wire.len() as u64, lost, full));
        assert_eq!(host_screen(&m), graphics);
        grph(&mut m);
        panel_has(&m, "PETSCII MIX");
        assert_live_screen(&m, &reference);
        grph(&mut m);
        assert_eq!(host_screen(&m), graphics);
        history_allocation(&m, 4096);
        expect_output(&mut m, b"");
    }
    let mut m = recording.clone();
    input(&mut m, b"\x93-cdefr\r\x12abc\x92\x9d\x94d\x14");
    let original = host_screen(&m);
    grph(&mut m);
    assert_eq!(&history_row(&m, 1)[1..7], b"-CDEFR");
    let row = history_row(&m, 2);
    assert_eq!(&row[1..4], b"ABC");
    assert!(row[41..44].iter().all(|&v| v & 2 == 2));
    grph(&mut m);
    assert_eq!(host_screen(&m), original);

    // A long press toggles only once. Cancel keeps the current host shift state.
    let mut held = base.clone();
    held.set_key(MatrixKey::new(8, 1).unwrap(), true);
    held.set_key(MatrixKey::new(8, 2).unwrap(), true);
    run(&mut held, 4_000_000);
    held.release_keys();
    run(&mut held, 1_000_000);
    panel_has(&held, "PETSCII MIX");
    expect_output(&mut held, b"");
    input(&mut held, b"\x8e");
    panel_has(&held, "PETSCII GRPH");
    fk(&mut held, 8);
    fk(&mut held, 8);
    grph(&mut held);
    panel_has(&held, "PETSCII MIX");
    disk_line(&mut held, "aA");
    expect_output(&mut held, b"A\xc1\r");

    // The same characters cross a physical scroll and advance during
    // repaint. Check both the displayed row and the next redraw.
    // In a one-screen allocation, the same 40 source bytes fit without
    // changing the ring size. LABEL stays protected on the last row.
    let mut single = base.clone();
    input(&mut single, b"\x93-cdefr");
    history_toggle(&mut single);
    fk(&mut single, 1);
    run(&mut single, 4000000);
    history_allocation(&single, 2300);
    input(&mut single, b"\r-cdefr");
    press(&mut single, 6, 5);
    run(&mut single, 1_000_000);
    let labels = host_screen(&single).0[960..].to_vec();
    grph(&mut single);
    assert_eq!(&host_screen(&single).0[..6], b"------");
    assert_eq!(&host_screen(&single).0[40..46], b"-CDEFR");
    assert_eq!(&host_screen(&single).0[960..], &labels);
    history_allocation(&single, 2300);
    history_toggle(&mut single);
    grph(&mut single);
    panel_has(&single, "PETSCII MIX");
    history_toggle(&mut single);
    grph(&mut single);
    panel_has(&single, "PETSCII GRPH");
    assert_eq!(&host_screen(&single).0[40..46], b"------");

    // Exercise every printable byte, including high aliases, right up
    // to the final column where writing one more cell would scroll.
    let mut full = base.clone();
    let mut mixed = base.clone();
    history_toggle(&mut full);
    fk(&mut full, 3);
    run(&mut full, 4_000_000);
    history_allocation(&full, 8192);
    let wire: Vec<u8> = (32..=127u8).chain(160..=255).cycle().take(999).collect();
    input(&mut full, b"\x93");
    input(&mut mixed, b"\x93\x0e");
    history_stream(&mut full, &wire);
    history_stream(&mut mixed, &wire);
    let before = host_screen(&full);
    grph(&mut full);
    assert_live_screen(&full, &mixed);
    grph(&mut full);
    assert_eq!(host_screen(&full), before);

    let mut live = recording.clone();
    let mut reference = base.clone();
    let prior = b"\x93first\r-cdefr\r";
    input(&mut live, prior);
    input(&mut reference, b"\x0e");
    input(&mut reference, prior);
    let incoming = [&[13u8; 24][..], &b"abcDEF0123456789\r".repeat(20)].concat();
    history_stream(&mut reference, &incoming);
    let (reads, lost, full) = live.audit_counts();
    assert_eq!(live.receive_serial(&incoming), incoming.len());
    grph(&mut live);
    run(&mut live, 6_000_000);
    assert_eq!(
        live.audit_counts(),
        (reads + incoming.len() as u64, lost, full)
    );
    assert_live_screen(&live, &reference);
    expect_output(&mut live, b"");
    println!(
        "PASS Enterprise PETSCII GRPH 98/103 bytes at {TEST_BAUD}, history, edits, inverse, handoff, bank {}",
        m.rex_bank()
    );
}

fn pet_receive(mut m: Machine) {
    input(&mut m, b"\x93");
    let (reads, lost, full) = m.audit_counts();
    // SHIFT + BREAK must stop the read without consuming the queued byte.
    for bit in [0, 7] {
        m.set_key(MatrixKey::new(8, bit).unwrap(), true);
    }
    assert_eq!(m.receive_serial(b"Z"), 1);
    run(&mut m, 70_000);
    assert_eq!(m.peek_memory(0xff86), 1);
    assert_eq!(m.audit_counts(), (reads, lost, full));
    m.release_keys();
    run(&mut m, 300_000);
    assert_eq!(m.audit_counts(), (reads + 1, lost, full));
    assert_eq!(m.dvi().unwrap().text()[0], b'Z');

    // A mismatched frame must go through the ROM, which substitutes FFh.
    let mut bad = m.clone();
    bad.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 7, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    input(&mut bad, b"A");
    let mut reference = m.clone();
    input(&mut reference, b"\xff");
    assert_eq!(host_screen(&bad), host_screen(&reference));
    assert_eq!(bad.peek_memory(0xff89), 0);
    assert_eq!(bad.audit_counts(), (reads + 2, lost, full));

    // A false ZMODEM prefix must replay, then both PET RETURN codes
    // must reset reverse video and keep the firmware cursor in sync.
    input(&mut m, b"**X*\x8d\x12R\r");
    assert_eq!(&m.dvi().unwrap().text()[..5], b"Z**X*");
    assert_eq!(word(&m, 0xf639), 0x0103);
    assert_eq!(word(&m, 0xf642), 0x0103);
    assert_eq!(m.peek_memory(0xf788), 0);
    input(&mut m, b"N");
    assert_ne!(history_row(&m, 2)[41] & 2, 0);
    assert_eq!(history_row(&m, 3)[41] & 2, 0);
    input(&mut m, &zh(0, 0));
    panel_has(&m, "ZMODEM receive request");
    expect_output(&mut m, b"");
    println!("PASS PETSCII BREAK, framing error, RETURN and ZMODEM bank {}", m.rex_bank());
}

fn petscii(mut m: Machine) {
    let mut flowed = m.clone();
    connect_stat(&mut flowed, 'p', 9600, true);
    assert_eq!(flowed.peek_memory(0xff42), 0);
    panel_has(&flowed, "9600  8N1D");
    quit_terminal(&mut flowed);
    assert_ne!(flowed.peek_memory(0xff42), 0);
    connect(&mut m, 'p');
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(TEST_BAUD, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let narrow = |m: &Machine| {
        assert_eq!(m.dvi().unwrap().columns(), 40);
        assert_eq!(m.peek_memory(0xf63c), 40);
        assert!(lcd(m).contains("PETSCII"), "{}", lcd(m));
    };
    narrow(&m);
    pet_receive(m.clone());
    press(&mut m, 6, 5);
    run(&mut m, 1_000_000);
    assert_eq!(
        &m.dvi().unwrap().text()[960..],
        b"F1   F2   F3   F4   Hist Menu File Exit "
    );
    press(&mut m, 6, 5);
    run(&mut m, 1_000_000);
    input(
        &mut m,
        b"\x93\xb0\xc0\xc0\xae\r\x7dHI\x7d\r\xad\x60\x60\xbd",
    );
    assert_eq!(&history_row(&m, 1)[1..5], b"\xf0\xf1\xf1\xf2");
    assert_eq!(&history_row(&m, 2)[1..5], b"\xf5HI\xf5");
    assert_eq!(&history_row(&m, 3)[1..5], b"\xf6\xf1\xf1\xf7");
    input(&mut m, b"\x13\x11\x11\x11\x1d\x1dABCD\x9d\x9d\x14Z");
    assert_eq!(&history_row(&m, 4)[3..6], b"AZD");
    input(&mut m, b"\x94\x91X");
    assert_eq!(&history_row(&m, 4)[3..7], b"AZ D");
    assert_eq!(history_row(&m, 3)[5], b'X');
    input(&mut m, b"\x93\x0eABC\x1c\xc1\xc2\xc3\x8eABC\x12R\x92R");
    let row = history_row(&m, 1);
    assert_eq!(&row[1..12], b"abcABCABCRR");
    assert_eq!((row[50] & 3, row[51] & 3), (3, 1));
    for (col, row) in [
        (5, 6),
        (5, 7),
        (5, 4),
        (5, 5),
        (6, 1),
        (7, 0),
        (7, 1),
        (7, 2),
        (7, 3),
    ] {
        press(&mut m, col, row);
    }
    expect_output(&mut m, b"\x91\x11\x9d\x1d\x14\x85\x89\x86\x8a");
    input(&mut m, b"\x0e");
    disk_line(&mut m, "aA");
    expect_output(&mut m, b"A\xc1\r");
    input(&mut m, b"\x93\x8e");
    input(&mut m, &[b'X'; 40]);
    input(&mut m, b"TAIL");
    assert_eq!(word(&m, 0xf639), 0x0502);
    let mut copy = m.clone();
    save_prompt(&mut copy, 's');
    save_name(&mut copy, "0:PET", "Screen saved");
    let saved = "X".repeat(40) + "\r\nTAIL" + &"\r\n".repeat(24);
    upload(&mut copy, "0:PET.DO", saved.as_bytes());

    history_toggle(&mut m);
    key(&mut m, '4');
    run(&mut m, 4_000_000);
    let mut normal = m.clone();
    history_toggle(&mut m);
    assert!(lcd(&m).contains("F5 Live"), "{}", lcd(&m));
    let frozen = host_screen(&m).0;
    for machine in [&mut normal, &mut m] {
        history_stream(machine, b"\r\x12REVERSE\x92\r");
        history_stream(machine, &[b'Z'; 81]);
    }
    assert_eq!(host_screen(&m).0, frozen);
    history_toggle(&mut m);
    assert_eq!(host_screen(&m), host_screen(&normal));
    assert_eq!(history_row(&m, 3), history_row(&normal, 3));
    let mut scrolling = m.clone();
    history_toggle(&mut scrolling);
    let lines = (0..31)
        .map(|i| format!("LINE {i:02}\r"))
        .collect::<String>();
    history_stream(&mut scrolling, lines.as_bytes());
    history_stream(&mut normal, lines.as_bytes());
    history_toggle(&mut scrolling);
    assert_eq!(word(&scrolling, 0xf639), word(&normal, 0xf639));
    assert_eq!(host_screen(&scrolling).0, host_screen(&normal).0);
    let switch = |m: &mut Machine, mode| {
        local_key(m, '6');
        key(m, 't');
        key(m, mode);
    };
    history_stream(&mut m, &b"OLD\r".repeat(32));
    let before = host_screen(&m);
    let count = m.peek_memory(H_COUNT);
    assert!(count > 0);
    switch(&mut m, 'a');
    panel_has(&m, "History restarts. DVI clears.");
    local_key(&mut m, '!');
    assert_eq!(host_screen(&m), before);
    assert_eq!(m.peek_memory(H_COUNT), count);
    for n in [6, 1, 1] {
        fk(&mut m, n);
    }
    panel_has(&m, "History restarts. DVI clears.");
    history_key(&mut m, 6, 7);
    assert_eq!(m.dvi().unwrap().columns(), 80);
    history_allocation(&m, 4096);
    assert_eq!(m.peek_memory(H_COUNT), 0);
    input(&mut m, b"\x1b[2;77HWIDE");
    expect_cells(&m, 2, 77, b"WIDE");
    switch(&mut m, 'p');
    panel_has(&m, "History restarts. DVI clears.");
    history_key(&mut m, 6, 7);
    history_allocation(&m, 4096);
    narrow(&m);
    quit_terminal(&mut m);
    assert_eq!(m.peek_memory(0xf63c), 40);
    println!("PASS PETSCII 40-column graphics, shift, keys, editing, save, frozen history, switching and flow restore");
}

// Ask a clone of the DVI firmware for one row including its inverse bits.
// Readback avoids comparing different blink and cursor phases.
fn history_row(m: &Machine, row: u8) -> Vec<u8> {
    let mut d = m.dvi().unwrap().clone();
    let width = d.columns();
    for b in [27, 89, 31 + row, 32] {
        d.host_write(1, 0);
        d.host_write(0, b);
        for _ in 0..100 {
            d.advance(200, model100_core::CPU_CLOCK_HZ);
        }
    }
    d.host_write(1, 1);
    d.host_write(0, b'k');
    let mut out = Vec::new();
    for _ in 0..2000 {
        d.advance(200, model100_core::CPU_CLOCK_HZ);
        if d.host_read(2) & 32 != 0 {
            out.push(d.host_read(0));
            if out.len() == width * 2 + 1 {
                break;
            }
        }
    }
    assert_eq!(out.len(), width * 2 + 1);
    assert_eq!(
        &out[1..=width],
        &host_screen(m).0[(row as usize - 1) * width..row as usize * width]
    );
    out
}
// H_START records the idle session stack top. Observe it between calls
// rather than sampling a transient ROM frame or interrupt handler.
fn history_allocation(m: &Machine, bytes: u16) {
    let mut sample = m.clone();
    let top = word(m, H_SP);
    let mut highest = 0;
    for _ in 0..4000 {
        highest = highest.max(sample.registers().sp);
        run(&mut sample, 1);
    }
    assert_eq!(top - highest, bytes, "scrollback RAM reserved");
}
fn history_memory(mut m: Machine) {
    let free = word(&m, 0xfbb6);
    let mut n = m.clone();
    history_allocation(&n, 0);
    history_toggle(&mut n);
    history_allocation(&n, 0);
    history_toggle(&mut n); // F5 cancels the size menu
    history_allocation(&n, 0);
    history_toggle(&mut n);
    key(&mut n, 's');
    history_allocation(&n, 2300);
    let mut disabled = n.clone();
    history_toggle(&mut disabled);
    history_allocation(&disabled, 2300 + 1114);
    key(&mut disabled, 'd');
    key(&mut disabled, 'y');
    run(&mut disabled, 4_000_000);
    history_allocation(&disabled, 0);
    xstart(&mut n, 'r', "AFTER.DO");
    peer(&mut n, b"", b"C");
    peer(&mut n, &packet(1, b"Hi", true), &[6]);
    peer(&mut n, &[4], &[6]);
    file(&n, b"AFTER DO", b"Hi\x1a");
    history_stream(&mut n, &b"first full width line goes here!\r\n".repeat(32));
    history_toggle(&mut n);
    assert!(lcd(&n).contains("1 screen   Rows"), "{}", lcd(&n));
    history_toggle(&mut n);
    restart(&mut n, 'a');
    history_toggle(&mut n);
    assert!(lcd(&n).contains("Enable history"));
    history_allocation(&n, 0);
    // Fill RAM through a real file transfer until about 5 KiB remain.
    let blocks = (word(&m, H_SP) - free - 5100) / 128;
    xstart(&mut m, 'r', "FILL.DO");
    peer(&mut m, b"", b"C");
    for i in 1..=blocks {
        peer(&mut m, &packet(i as u8, &[65; 128], true), &[6]);
    }
    peer(&mut m, &[4], &[6]);
    history_toggle(&mut m);
    key(&mut m, '8');
    assert!(lcd(&m).contains("Not enough RAM"), "{}", lcd(&m));
    history_toggle(&mut m);
    key(&mut m, '4');
    assert!(lcd(&m).contains("Not enough RAM"), "{}", lcd(&m));
    history_toggle(&mut m);
    key(&mut m, 's');
    let disk = image(&m, 0).to_vec();
    save_prompt(&mut m, 'h');
    save_name(&mut m, "0:LOW", "RAM or directory full");
    panel_has(&m, "Enter Save");
    local_key(&mut m, '!');
    expect_output(&mut m, b"");
    assert_eq!(image(&m, 0), disk);
    history_allocation(&m, 2300);
    history_stream(&mut m, &b"Here is a typical line of text.\r\n".repeat(30));
    history_toggle(&mut m);
    assert!(lcd(&m).contains("1 screen   Rows"));
    file(
        &m,
        b"FILL  DO",
        &[vec![65; blocks as usize * 128], vec![26]].concat(),
    );
    println!("PASS history low RAM, F7, F8 and dynamic release");
}

fn frozen_page(mut m: Machine) {
    m.printer(0, 0);
    history_toggle(&mut m);
    fk(&mut m, 2);
    run(&mut m, 6_000_000);
    let pet = m.dvi().unwrap().columns() == 40;
    let end = if pet { "\r" } else { "\r\n" };
    let lines = (0..45)
        .map(|i| format!("  {i:02}{end}"))
        .collect::<String>();
    history_stream(&mut m, lines.as_bytes());
    let mut live = m.clone();
    history_toggle(&mut m);
    history_key(&mut m, 5, 6);
    panel_has(&m, "F6 Print page");
    panel_has(&m, "F7 Save page");
    let range = lcd(&m)[280..].to_owned();
    let page = host_screen(&m).0;
    assert_ne!(page, host_screen(&live).0);
    let first = if pet { 20 } else { 21 };
    let expected = (first..45)
        .map(|i| format!("  {i:02}\r\n"))
        .collect::<String>();
    let mut offline = m.clone();
    offline.printer(0, u128::MAX);
    fk(&mut offline, 6);
    run(&mut offline, 16_000_000);
    panel_has(&offline, "Printer not ready");
    assert_eq!(host_screen(&offline).0, page);
    fk(&mut offline, 7);
    panel_has(&offline, "Esc Cancel");
    fk(&mut offline, 8);
    panel_has(&offline, "F5 Live");
    input(&mut m, b"LIVE");
    input(&mut live, b"LIVE");
    fk(&mut m, 6);
    run(&mut m, 12_000_000);
    panel_has(&m, "Sent to printer");
    assert_eq!(m.paper(), expected.as_bytes());
    assert_eq!(&lcd(&m)[280..], range);
    fk(&mut m, 7);
    panel_has(&m, "Save screen to");
    save_name(&mut m, "1:PAGE", "Screen saved");
    assert_eq!(&lcd(&m)[280..], range);
    fk(&mut m, 7);
    save_name(&mut m, "1:PAGE", "File exists");
    local_key(&mut m, '!');
    panel_has(&m, "F5 Live");
    assert_eq!(host_screen(&m).0, page);
    history_key(&mut m, 7, 1);
    history_key(&mut m, 5, 6);
    assert_eq!(host_screen(&m).0, page);
    history_toggle(&mut m);
    assert_live_screen(&m, &live);
    upload(&mut m, "1:PAGE.DO", expected.as_bytes());
    println!("PASS frozen history page print/save");
}
