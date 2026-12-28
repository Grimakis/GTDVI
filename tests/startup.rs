use super::*;

fn guard(m: &Machine, src: &Machine, phase: &str) {
    assert_eq!(himem(m), 58263, "{phase}");
    assert_eq!(word(m, 0xf5f7), 0xe6e8, "{phase}");
    assert_eq!(m.peek_memory(0xfffc), 255, "{phase}");
    assert_eq!(word(m, 0xfb0c), 0x7ff3, "{phase}");
    for (a, b) in [
        (0xfada, 0xfb3a),
        (0xf999, 0xfa8c),
        (0xfbae, 0xfbb8),
        (0x8000, word(src, 0xfbb6)),
    ] {
        let diff = (a..b).find(|&i| m.peek_memory(i) != src.peek_memory(i));
        assert!(
            diff.is_none(),
            "{phase} bank {} changed {diff:x?}",
            m.rex_bank()
        );
    }
}
fn launch(m: &mut Machine) {
    command(m, "GTDVI");
    run(m, 5_000_000);
    assert!(lcd(m).contains("Start terminal") || crt(m).contains("Start terminal"));
    key(m, 't');
    run(m, 9_000_000);
    panel_has(m, "F8 Exit");
    assert_eq!(m.peek_memory(0xff43), 255);
}
fn quit(m: &mut Machine) {
    fk(m, 8);
    assert!(!lcd(m).contains("Discard history"));
    panel_has(m, "Exit to Model 100 MENU?");
    key(m, 'y');
    run(m, 6_000_000);
    check_disk(m);
    assert_eq!(m.peek_memory(0xff43), 0);
}
fn warm(m: &Machine, src: &Machine, phase: &str) {
    let mut n = m.clone();
    n.release_keys();
    n.reset();
    run(&mut n, 22_000_000);
    check_disk(&n);
    guard(&n, src, phase);
    assert_eq!(n.peek_memory(0xff43), 0, "{phase} UART");
    launch(&mut n);
    input(&mut n, b"AGAIN");
    key(&mut n, 'g');
    expect_output(&mut n, b"g");
    quit(&mut n);
    guard(&n, src, phase);
    println!("PASS reset {phase} bank {}", n.rex_bank());
}
fn at_pc(n: &mut Machine, pc: u16) {
    for _ in 0..1_500_000 {
        run(n, 1);
        if n.registers().pc == pc {
            return;
        }
    }
    panic!("missed {pc:x} {}", lcd(n));
}
fn open_recovery(m: &mut Machine) {
    command(m, "GTDVI");
    run(m, 6_000_000);
    assert!(
        lcd(m).contains("U Unload Disk BASIC") || crt(m).contains("U Unload Disk BASIC"),
        "LCD {} CRT {}",
        lcd(m),
        crt(m)
    );
}

fn confirm_recovery(m: &mut Machine) {
    key(m, 'u');
    assert!(lcd(m).contains("Clear vars?") || crt(m).contains("Clear vars?"));
}

fn recovered(m: &Machine, src: &Machine) {
    assert_eq!(himem(m), 62960, "{}", lcd(m));
    assert_eq!(m.peek_memory(0xf5f6), 0xc9);
    assert_eq!(m.peek_memory(0xf5ff), 0xc9);
    for i in 0..48 {
        assert_eq!(
            word(m, 0xfada + 2 * i),
            if i < 29 { 0x7ff3 } else { 0x08db }
        );
    }
    assert!(lcd(m).contains("Select:"), "{}", lcd(m));
    for a in 0x8000..word(src, 0xfbb2) {
        assert_eq!(m.peek_memory(a), src.peek_memory(a), "file arena {a:x}");
    }
    for a in 0xf9ba..0xfa8c {
        assert_eq!(m.peek_memory(a), src.peek_memory(a), "directory {a:x}");
    }
}

fn battery_restart(src: &Machine) -> Machine {
    // Power up a fresh machine with only the battery-backed RAM carried over.
    let mut m = Machine::new(
        MachineConfig {
            ram_size: RamSize::KiB32,
        },
        RomImage::system(fs::read(env::args().nth(1).unwrap()).unwrap()).unwrap(),
    );
    assert!(m.restore_battery_ram(src.battery_ram()));
    m.attach_rex(fs::read("flash.bin").unwrap());
    m
}

// Start from LCD MENU with Disk BASIC resident. With the REX bank lost
// the installed RAM launcher has to handle the entire unload itself.
pub(super) fn detached_unload(src: &Machine) {
    for lost in [false, true] {
        let mut m = if lost {
            let mut cold = battery_restart(src);
            run(&mut cold, 40_000_000);
            assert_eq!(cold.rex_bank(), 0);
            cold
        } else {
            let mut live = src.clone();
            live.set_dvi(None);
            live
        };
        check_disk(&m);
        let bank = m.rex_bank();
        command(&mut m, "GTDVI");
        run(&mut m, 6_000_000);
        panel_has(&m, "Unload Disk BASIC");
        assert_eq!(lcd(&m).contains("No GTDVI ROM"), lost);
        assert!(!lcd(&m).contains("Start terminal"));
        key(&mut m, 'u');
        panel_has(&m, "Y/N");
        let mut cancel = m.clone();
        key(&mut cancel, 'n');
        run(&mut cancel, 6_000_000);
        check_disk(&cancel);
        guard(&cancel, src, "detached cancel");

        // A hook changed after the prompt must still block removal.
        let mut late = m.clone();
        let mut ram = late.battery_ram().to_vec();
        ram[0xfb0c - 0x8000] = 0;
        assert!(late.restore_battery_ram(&ram));
        key(&mut late, 'y');
        run(&mut late, 6_000_000);
        assert_eq!(late.peek_memory(0xfb0c), 0);
        assert_eq!(himem(&late), 58263);

        key(&mut m, 'y');
        run(&mut m, 8_000_000);
        recovered(&m, src);
        assert_eq!(m.rex_bank(), bank);
        println!("PASS detached Disk BASIC unload, cancel and hook recheck, bank {bank}");
    }
}

// Simulate loss of the physical card selection independently of a CPU reset.
pub(super) fn recovery(src: &Machine, firmware: &Path, saved: &[u8]) {
    let mut lost = src.clone();
    lost.reset_card();
    open_recovery(&mut lost);
    let mut back = lost.clone();
    key(&mut back, 'q');
    run(&mut back, 6_000_000);
    check_disk(&back);
    guard(&back, src, "back");
    for a in 0xf789..0xf88a {
        assert_eq!(
            back.peek_memory(a),
            src.peek_memory(a),
            "key definition {a:x}"
        );
    }
    confirm_recovery(&mut lost);
    let mut cancel = lost.clone();
    key(&mut cancel, 'n');
    run(&mut cancel, 6_000_000);
    check_disk(&cancel);
    guard(&cancel, src, "cancel");
    // Stop at the second validation, after Y with interrupts masked. Fault
    // one byte at a time, then examine Z before returning to the caller.
    // Never execute the deliberately invalid vector.
    let mut probe = lost.clone();
    probe.set_key(FileImport::text_key('y').unwrap().0, true);
    at_pc(&mut probe, 0xf69f);
    probe.release_keys();
    let resume = word(&probe, probe.registers().sp);
    let mut control = probe.clone();
    at_pc(&mut control, resume);
    assert_ne!(control.registers().flags & 0x40, 0);
    for a in (0xfada..0xfb3a).chain(0xf5f4..0xf5f9).chain([0xf5ff]) {
        let mut test = probe.clone();
        let mut ram = test.battery_ram().to_vec();
        ram[a - 0x8000] ^= 1;
        assert!(test.restore_battery_ram(&ram));
        at_pc(&mut test, resume);
        assert_eq!(
            test.registers().flags & 0x40,
            0,
            "accepted changed byte {a:x}"
        );
    }
    println!("PASS both bytes of all 48 hooks, Disk BASIC layout and timer recheck");

    // A change after the prompt must invalidate the confirmation. Use the
    // emulator's battery image here only, to model an asynchronous change.
    let mut late = lost.clone();
    let mut ram = late.battery_ram().to_vec();
    ram[0xfb0c - 0x8000] = 0;
    assert!(late.restore_battery_ram(&ram));
    key(&mut late, 'y');
    run(&mut late, 6_000_000);
    assert_eq!(late.peek_memory(0xfb0c), 0);
    assert_eq!(himem(&late), 58263);
    assert!(lcd(&late).contains("Select:"));
    file(&late, b"GTDVI   ", saved);

    // Interrupt the actual BASIC statement, the reset vector handoff,
    // both halves of the stock hook reset, and the final disarm.
    let mut mid = lost.clone();
    mid.set_key(FileImport::text_key('y').unwrap().0, true);
    for pc in [
        0x054f, 0xf6e3, 0xf6e8, 0x7ed0, 0x7edc, 0x7ee0, 0xf6f3, 0xf6f6, 0x5797,
    ] {
        at_pc(&mut mid, pc);
        mid.release_keys();
        let mut interrupted = mid.clone();
        interrupted.reset();
        if pc == 0x7ed0 {
            at_pc(&mut interrupted, 0x7ed0);
            interrupted.reset();
        }
        run(&mut interrupted, 40_000_000);
        if pc == 0x054f || pc == 0xf6e3 {
            check_disk(&interrupted);
            guard(&interrupted, src, "before commit");
        } else {
            recovered(&interrupted, src);
        }
    }
    println!("PASS warm resets before, during and after unload, including a second reset");
    key(&mut lost, 'y');
    run(&mut lost, 8_000_000);
    recovered(&lost, src);

    // Exercise the real interpreter and a benign change to the unused TERM vector.
    let mut blocked = src.clone();
    press(&mut blocked, 6, 7);
    command(&mut blocked, "POKE64268,0");
    command(&mut blocked, "MENU");
    run(&mut blocked, 6_000_000);
    assert_eq!(blocked.peek_memory(0xfb0c), 0);
    blocked.reset_card();
    let before = hooks(&blocked);
    command(&mut blocked, "GTDVI");
    run(&mut blocked, 6_000_000);
    assert!(lcd(&blocked).contains("Blocked") || crt(&blocked).contains("Blocked"));
    key(&mut blocked, 'u');
    run(&mut blocked, 6_000_000);
    assert_eq!(hooks(&blocked), before);
    assert_eq!(himem(&blocked), 58263);
    file(&blocked, b"GTDVI   ", saved);

    let mut m = battery_restart(src);
    boot_dvi(&mut m, firmware);
    check_disk(&m);
    assert_eq!(m.rex_bank(), 0);
    guard(&m, src, "power cycle");
    open_recovery(&mut m);
    for stage in ["offer", "confirmation"] {
        if stage == "confirmation" {
            confirm_recovery(&mut m);
        }
        let mut reset = m.clone();
        reset.reset();
        run(&mut reset, 40_000_000);
        check_disk(&reset);
        guard(&reset, src, stage);
        open_recovery(&mut reset);
    }
    key(&mut m, 'y');
    run(&mut m, 8_000_000);
    recovered(&m, src);
    assert_eq!(m.rex_bank(), 0);
    file(&m, b"GTDVI   ", saved);
    command(&mut m, "REXMGR");
    run(&mut m, 13_000_000);

    assert!(lcd(&m).contains("REX4.9"));
    m.set_key(MatrixKey::new(8, 1).unwrap(), true);
    key(&mut m, 'i');
    assert!(lcd(&m).contains("GTDVI *"), "{}", lcd(&m));
    press(&mut m, 6, 7);
    run(&mut m, 9_000_000);
    panel_has(&m, "Start blocked");
    key(&mut m, 'q');
    run(&mut m, 5_000_000);
    assert!(lcd(&m).contains("Select:"), "{}", lcd(&m));
    m.set_key(MatrixKey::new(8, 1).unwrap(), true);
    key(&mut m, 'x');
    key(&mut m, 'y');
    command(&mut m, "GTDVI");
    run(&mut m, 6_000_000);
    panel_has(&m, "Start Disk BASIC");
    start_disk(&mut m);
    m.set_serial_connected(true);
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(2400, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    launch(&mut m);
    input(&mut m, b"AFTER");
    key(&mut m, 'g');
    expect_output(&mut m, b"g");
    quit(&mut m);
    file(&m, b"GTDVI   ", saved);
    println!(
        "PASS RAM-only recovery, cancel, conflict, card loss, power cycle, REXMGR and reconnect"
    );
}

fn boundaries(src: &Machine) {
    let mut n = src.clone();
    disk_type(&mut n, "GTDVI");
    n.set_key(MatrixKey::new(6, 7).unwrap(), true);
    at_pc(&mut n, word(src, file_address(src, b"GTDVI   ") + 4));
    n.release_keys();
    warm(&n, src, "launcher");
    run(&mut n, 7_000_000);
    warm(&n, src, "switcher");
    n.set_key(FileImport::text_key('t').unwrap().0, true);
    at_pc(&mut n, 0x17e6);
    n.release_keys();
    warm(&n, src, "STAT");
    at_pc(&mut n, 0x6ec5);
    warm(&n, src, "UART open");
    run(&mut n, 8_000_000);
    panel_has(&n, "F8 Exit");
    fk(&mut n, 8);
    n.set_key(FileImport::text_key('y').unwrap().0, true);
    at_pc(&mut n, 0x6ecb);
    n.release_keys();
    warm(&n, src, "UART close");
    at_pc(&mut n, 0x5797);
    warm(&n, src, "MENU entry");
}
pub(super) fn workflow(m: &mut Machine) {
    m.set_serial_connected(true);
    m.set_serial_line(Some(
        model100_core::SerialLineSettings::new(2400, 8, model100_core::SerialParity::None, 1)
            .unwrap(),
    ));
    let src = m.clone();
    boundaries(&src);
    launch(m);
    guard(m, &src, "launch");
    assert!(!lcd(m).contains("Discard history"));
    input(m, b"HELLO");
    key(m, 'g');
    expect_output(m, b"g");
    warm(m, &src, "live");
    history_toggle(m);
    fk(m, 2);
    run(m, 6_000_000);
    history_stream(m, b"0123456789\r\n".repeat(35).as_slice());
    history_toggle(m);
    history_key(m, 5, 6);
    panel_has(m, "F5 Live");
    warm(m, &src, "frozen");
    let mut confirm = m.clone();
    fk(&mut confirm, 4);
    panel_has(&confirm, "stop recording");
    warm(&confirm, &src, "history confirmation");
    fk(m, 8);
    run(m, 5_000_000);
    for k in ['8', '!'] {
        fk(m, 8);
        panel_has(m, "The serial port will close.");
        check_confirmation(m);
        input(m, b"XYZ");
        local_key(m, k);
        panel_has(m, "F8 Exit");
        expect_output(m, b"");
        history_allocation(m, 4096);
    }
    assert!(crt(m).contains("XYZXYZ"), "{}", crt(m));
    let mut reset = m.clone();
    fk(&mut reset, 6);
    fk(&mut reset, 4);
    panel_has(&reset, "Reset terminal");
    warm(&reset, &src, "reset confirmation");
    fk(m, 8);
    panel_has(m, "The serial port will close.");
    panel_has(m, "Discard history");
    warm(m, &src, "prompt");
    key(m, 'y');
    run(m, 6_000_000);
    check_disk(m);
    guard(m, &src, "exit");
    warm(m, &src, "menu");
    launch(m);
    quit(m);
    guard(m, &src, "repeat");
}
pub(super) fn direct_menu(fixed: Machine, firmware: &Path) {
    for (mode, stat, want) in [
        ("DUMB", "68N1D", "DUMB"),
        ("VT100", "88N1E", "VT100"),
        ("VT52", "87E1D", "VT52"),
        ("ANSI", "68N1D", "ANSI-BBS"),
        ("PET", "68N1D", "PETSCII GRPH"),
        ("PET", "88N1H", "PETSCII GRPH"),
        ("MIX", "68N1D", "PETSCII MIX"),
        ("BOGUS", "08N1D", "DUMB"),
        ("4U", "68N1D", "DUMB"),
        ("3X", "68N1D", "DUMB"),
        ("0C5", "68N1D", "DUMB"),
        ("VT100", "68N1D:MENU", "VT100"),
    ] {
        let mut m = fixed.clone();
        boot_dvi(&mut m, firmware);
        press(&mut m, 6, 7);
        disk_line(&mut m, r#"OPEN "DIAL.DO" FOR OUTPUT AS 1"#);
        disk_line(&mut m, r#"PRINT #1,"PREFIX=";CHR$(34);"C";CHR$(34)"#);
        let mut lines = [
            format!("TERM={}", match mode {
                "ANSI" => "0A", "VT100" => "2U", "VT52" => "3C", "DUMB" => "1M",
                "PET" => "4", "MIX" => "5", "BOGUS" => "2", _ => mode
            }),
            format!("STAT={stat}"),
            "Site,host,0M".into(),
        ];
        if mode == "VT52" {
            let last = lines.len() - 2;
            lines.swap(0, last);
        }
        for line in lines {
            disk_line(&mut m, &format!(r#"PRINT #1,"{line}""#));
        }
        command(&mut m, "CLOSE");
        command(&mut m, "CALL63012");
        key(&mut m, 'l');
        run(&mut m, 6_000_000);
        m.set_serial_connected(true);
        let base = m.clone();
        let serial = if stat.len() == 5 && !stat.starts_with('0') {
            stat
        } else {
            "68N1D"
        };
        command(&mut m, "GTDVI");
        run(&mut m, 5_000_000);
        let preview = want.replace("PETSCII", "PET");
        panel_has(&m, &format!("T  Start terminal  {preview}  {serial}"));
        panel_has(&m, "U  Unload Disk BASIC");
        assert!(!lcd(&m).contains("hook"));
        let mut back = m.clone();
        key(&mut back, 'q');
        run(&mut back, 5_000_000);
        check_disk(&back);
        guard(&back, &base, "back");
        key(&mut m, 't');
        run(&mut m, 9_000_000);
        panel_has(&m, want);
        assert_eq!(m.peek_memory(0xfd34),match mode { "VT100"=>3, "VT52"=>0,"DUMB"=>2,_=>1 });
        panel_has(&m, "F8 Exit");
        assert_eq!(&lcd(&m)[34..38], &serial[1..]);
        for (i, b) in serial.bytes().enumerate() {
            let native = if b == b'H' { b'D' } else { b };
            assert_eq!(m.peek_memory(0xf65b + i as u16), native);
        }
        if stat == "88N1E" {
            m.set_serial_line(Some(
                model100_core::SerialLineSettings::new(
                    9600,
                    8,
                    model100_core::SerialParity::None,
                    1,
                )
                .unwrap(),
            ));
            peer(&mut m, b"HI\x1b[6n", b"\x1b[1;3R");
            for n in [6, 6, 5] {
                fk(&mut m, n);
            }
            panel_has(&m, "Site");
            history_key(&mut m, 6, 7);
            history_key(&mut m, 6, 7);
            expect_output(&mut m, b"Chost\r");
            panel_has(&m, "ANSI-BBS");
            assert_eq!(m.peek_memory(0xfd34),2);
        }
        if mode == "DUMB" {
            m.set_serial_line(Some(
                model100_core::SerialLineSettings::new(
                    2400,
                    8,
                    model100_core::SerialParity::None,
                    1,
                )
                .unwrap(),
            ));
            let mut n = m.clone();
            manage(&mut n, 1, 0, "DIAL.DO");
            fk(&mut n, 4);
            run(&mut n, 6_000_000);
            panel_has(&n, "PREFIX");
            warm(&n, &base, "TEXT");
            disk_type(&mut n, "Added");
            fk(&mut n, 8);
            run(&mut n, 5_000_000);
            panel_has(&n, "Files RAM:");
            fk(&mut n, 8);
            quit(&mut n);
            let mut n = m.clone();
            download(&mut n, "RAM:TEST.DO", b"OK");
            file(&n, b"TEST  DO", b"OK\x1a");
            quit(&mut n);
            launch(&mut n);
            file(&n, b"TEST  DO", b"OK\x1a");
            upload(&mut n, "RAM:TEST.DO", b"OK");
        }
        quit(&mut m);
        guard(&m, &base, mode);
        launch(&mut m);
        panel_has(&m, want);
        quit(&mut m);
        println!("PASS profile {mode} {stat}");
    }

    if Path::new("original.img").exists() {
        let mut old = fixed.clone();
        attach_dvi(&mut old, firmware);
        old.dvi_mut()
            .unwrap()
            .mount(0, Some(fs::read("original.img").unwrap()))
            .unwrap();
        old.reset();
        run(&mut old, 40_000_000);
        check_disk(&old);
        press(&mut old, 6, 7);
        command(&mut old, "CALL63012");
        key(&mut old, 'l');
        run(&mut old, 6_000_000);
        check_disk(&old);
        workflow(&mut old);
        println!("PASS 1983 DVI workflow");
    }

    let mut m = fixed.clone();
    boot_dvi(&mut m, firmware);
    check_disk(&m);
    press(&mut m, 6, 7);
    command(&mut m, "10 PRINT 12345");
    disk_line(&mut m, r#"SAVE "TEST.BA""#);
    disk_line(&mut m, r#"OPEN "KEEP.DO" FOR OUTPUT AS 1"#);
    disk_line(&mut m, r#"PRINT #1,"KEEP""#);
    command(&mut m, "CLOSE");
    disk_line(&mut m, r#"SAVEM "TEST.CO",32768,32799,32768"#);
    command(&mut m, "CALL63012");
    key(&mut m, 'l');
    run(&mut m, 6_000_000);
    check_disk(&m);
    workflow(&mut m);
    // Replace the option ROM with an unrelated image and retain the file arena.
    let mut removed = m.clone();
    removed.set_option_rom(Some(RomImage::new(vec![0xff; 32768]).unwrap()));
    run(&mut removed, 40_000_000);
    check_disk(&removed);
    open_recovery(&mut removed);
    confirm_recovery(&mut removed);
    key(&mut removed, 'y');
    run(&mut removed, 8_000_000);
    recovered(&removed, &m);
    println!("PASS replaced fixed ROM with BASIC, DO and CO files");
    // The stock TERM F6 vector must still behave as it did before launch.
    command(&mut m, "TELCOM");
    command(&mut m, "STAT 68N1D");
    fk(&mut m, 4);
    fk(&mut m, 6);
    assert!(!lcd(&m).contains(&terminal_header()));
    assert_eq!(word(&m, 0xfb0c), 0x7ff3);
    key(&mut m, 'g');
    expect_output(&mut m, b"g");
    fk(&mut m, 8);
    command(&mut m, "Y");
    fk(&mut m, 8);
    check_disk(&m);
    println!("PASS stock TELCOM after GTDVI");
}

// Check the table at UART shutdown, before MENU can mask a bad restore.
pub(super) fn function_keys(mut base: Machine) {
    press(&mut base, 6, 7);
    run(&mut base, 5_000_000);
    for n in 1..=8 {
        disk_line(
            &mut base,
            &format!("KEY {n},\"PRINT {}\"+CHR$(13)", 841 + n),
        );
    }
    let definitions = key_table(&base);
    for (i, slot) in definitions.chunks_exact(16).enumerate() {
        assert!(slot.starts_with(format!("PRINT {}\r", 842 + i).as_bytes()));
    }
    for launcher in [false, true] {
        let mut m = base.clone();
        if launcher {
            if m.rex_bank() == 0 {
                command(&mut m, "CALL63012");
                key(&mut m, 'l');
            } else {
                command(&mut m, "MENU");
            }
            run(&mut m, 6_000_000);
            check_disk(&m);
            command(&mut m, "GTDVI");
            run(&mut m, 5_000_000);
            assert_eq!(key_table(&m), vec![0; 128]);
        } else {
            command(&mut m, "CALL63012");
            assert_eq!(key_table(&m), definitions);
        }
        let expected = key_table(&m);
        connect(&mut m, 'v');
        let mut lost = m.clone();
        lost.set_dvi(None);
        at_pc(&mut lost, 0x6ecb);
        assert_eq!(key_table(&lost), expected);
        fk(&mut m, 8);
        m.set_key(FileImport::text_key('y').unwrap().0, true);
        at_pc(&mut m, 0x6ecb);
        m.release_keys();
        assert_eq!(key_table(&m), expected);
        run(&mut m, 7_000_000);
        check_disk(&m);
        command(&mut m, "BASIC");
        run(&mut m, 5_000_000);
        assert_eq!(key_table(&m), definitions);
        for n in 1..=8 {
            fk(&mut m, n);
            let value = format!(" {}", 841 + usize::from(n));
            assert!(lcd(&m).contains(&value) || crt(&m).contains(&value));
        }
    }
    println!(
        "PASS BASIC and MENU key restoration on exit and DVI loss, bank {}",
        base.rex_bank()
    );
}

// Fill the actual Disk BASIC arena, including the REX manager and launcher
// when present. Exercise the last accepted file end and the first refusal.
pub(super) fn low_memory(base: &Machine) {
    const LIMIT: u16 = 0xe000 - 256;
    for end in [LIMIT, LIMIT - 1] {
        let mut m = base.clone();
        command(&mut m, "BASIC");
        run(&mut m, 5_000_000);
        // Leave one byte for the text file terminator.
        let n = end - word(&m, 0xfbb6) - 1;
        disk_line(&mut m, r#"OPEN "RAM:PAD.DO" FOR OUTPUT AS 1"#);
        disk_line(
            &mut m,
            &format!("FOR I=1 TO {}:PRINT#1,STRING$(200,88);:NEXT", n / 200),
        );
        run(&mut m, 75_000_000);
        disk_line(&mut m, &format!("PRINT#1,STRING$({},88);", n % 200));
        run(&mut m, 8_000_000);
        command(&mut m, "CLOSE");
        run(&mut m, 8_000_000);
        command(&mut m, "CLEAR");
        let mut data = vec![b'X'; usize::from(n)];
        data.push(26);
        file(&m, b"PAD   DO", &data);
        assert_eq!(word(&m, 0xfbb6), end);
        command(&mut m, "CALL63012");
        panel_has(&m, "Start terminal");
        assert_eq!(word(&m, 0xfbb6), end);
        if end == LIMIT {
            key(&mut m, 't');
            panel_has(&m, "Not enough RAM to start GTDVI.");
            assert_eq!(m.peek_memory(0xff43), 0);
        } else {
            connect(&mut m, 'a');
            assert_eq!(word(&m, 0xfbb6), end);
            input(&mut m, b"ABCDE\x1b[2D\x1b[P");
            expect_cells(&m, 1, 1, b"ABCE ");
            fk(&mut m, 7);
            panel_has(&m, "Files RAM:");
            panel_has(&m, "PAD.DO");
            // Editing the CRT while Files is open must preserve its RAM cache.
            let cache = |m: &Machine| {
                (0xf6e0..0xf780)
                    .map(|a| m.peek_memory(a))
                    .collect::<Vec<_>>()
            };
            let before = cache(&m);
            input(&mut m, b"\x1b[1;2H\x1b[@Z");
            expect_cells(&m, 1, 1, b"AZBCE ");
            assert_eq!(cache(&m), before);
            panel_has(&m, "PAD.DO");
            fk(&mut m, 2);
            panel_has(&m, "Not enough RAM to read directory");
            fk(&mut m, 8);
            for n in [6, 6, 5] {
                fk(&mut m, n);
            }
            panel_has(&m, "Create RAM:DIAL.DO");
            fk(&mut m, 8);
            fk(&mut m, 8);
            fk(&mut m, 8);
            history_toggle(&mut m);
            key(&mut m, 's');
            panel_has(&m, "Not enough RAM");
            quit_terminal(&mut m);
        }
        assert_eq!(word(&m, 0xfbb6), end);
        file(&m, b"PAD   DO", &data);
        println!(
            "PASS low memory, intact PAD.DO at file end {end:04X} bank {}",
            m.rex_bank()
        );
    }
}
