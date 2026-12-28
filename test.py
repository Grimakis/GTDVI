"""Run GTDVI with a temporary copy of the Rust M100 core."""
from pathlib import Path
from tempfile import TemporaryDirectory
import argparse
import hashlib
import zipfile
import shutil
import subprocess
import build

ROOT = Path(__file__).resolve().parent


def rex_flash(package, switcher):
    expected = "c4597423d922dd437aad752b43996369a5729ce7c9188078bbd9589c2bab05cb"
    if hashlib.sha256(package.read_bytes()).hexdigest() != expected:
        raise ValueError("Expected the original M100 4.9 revision 260 rebuild ZIP")
    with zipfile.ZipFile(package) as archive:
        manager = bytearray(archive.read("RXF149.BR"))
    assert len(manager) == 32768 and manager[0x6160:0x6167] == b"\xc8TS-DOS"
    manager[0x6161:0x6167] = b"GTDVI "
    flash = bytearray([255]) * 1048576
    flash[:65536] = manager * 2
    flash[8*32768:9*32768] = switcher
    return flash


def instrument(core):
    shutil.copy(ROOT / "tests/rex.rs", core / "rex.rs")
    path = core / "lib.rs"
    source = path.read_text()
    edits = [
        ("option_rom: None,", "option_rom: None, rex: Default::default(),"),
        ("struct MachineBus {", "struct MachineBus { rex: rex::Rex,"),
        ("impl Bus for MachineBus {", """
mod rex;
impl Bus for MachineBus {"""),
        ("fn read_opcode(&mut self, address: u16) -> u8 {\n        self.peek(address)",
         "fn read_opcode(&mut self, address: u16) -> u8 {\n        self.fetch(address)"),
        ("let value = self.peek(address);", "let value = self.fetch(address);"),
    ]
    for before, after in edits:
        if source.count(before) != 1:
            raise ValueError(f"Check emulator API for {before!r}")
        source = source.replace(before, after)
    path.write_text(source)


def printer_fixture(core):
    """Observe actual falling strobe edges in the disposable M100 bus."""
    path = core / "lib.rs"
    source = path.read_text()
    for old, new in [
        ("struct MachineBus {", """struct MachineBus {
    paper: Vec<u8>, busy_until: u128, printer_delay: u128,"""),
        ("rex: Default::default(),", """rex: Default::default(),
            paper: Vec::new(), busy_until: 0, printer_delay: 0,"""),
        ("let pins = if self.pio.serial_external()", "let mut pins = if self.pio.serial_external()"),
        ("Some(pins | u8::from(self.rtc.data_out()))", """if self.cycles < self.busy_until {
                    pins = (pins & !6) | 4;
                }
                Some(pins | (u8::from(self.hold_cts) << 4) | u8::from(self.rtc.data_out()))"""),
        ("self.control_latch = value & 0x0f;", """if self.control_latch & 2 != 0 && value & 2 == 0 {
                    assert!(self.cycles >= self.busy_until, "strobe while printer busy");
                    self.paper.push(self.pio.output_pins()[0].unwrap());
                    self.busy_until = self.cycles.saturating_add(self.printer_delay);
                }
                self.control_latch = value & 0x0f;"""),
        ("    pub fn peek_memory", """    pub fn printer(&mut self, delay: u128, busy: u128) {
        self.bus.paper.clear();
        self.bus.printer_delay = delay;
        self.bus.busy_until = self.bus.cycles.saturating_add(busy);
    }
    pub fn paper(&self) -> &[u8] { &self.bus.paper }
    pub fn peek_memory""")
    ]:
        if source.count(old) != 1:
            raise ValueError(f"Check printer adapter for {old!r}")
        source = source.replace(old, new)
    path.write_text(source)


def audit_counters(core, fast_pop, q_count):
    """Observe receive loss in the temporary core without changing guest cycles."""
    for name, edits in [
        ("uart.rs", [
            ("    overrun: bool,", "    overrun: bool, pub(crate) lost: u64,"),
            ("self.overrun = self.data_ready;",
             "self.overrun = self.data_ready; self.lost += u64::from(self.overrun);"),
        ]),
        ("lib.rs", [
            ("struct MachineBus {", "struct MachineBus { dequeues: u64, full_returns: u64, hold_cts: bool,"),
            ("rex: Default::default(),", "rex: Default::default(), dequeues: 0, full_returns: 0, hold_cts: false,"),
            ("fn read_opcode(&mut self, address: u16) -> u8 {",
             """fn read_opcode(&mut self, address: u16) -> u8 {
        // Count DCR M on the receive count in either routine. A BREAK
        // or an error fallback alone has not consumed a byte.
        self.dequeues += u64::from((self.control_latch & 1 == 0 && address == 0x6d98)
            || (self.control_latch & 1 != 0 && address == FAST_POP));
        if self.control_latch & 1 == 0 && address == 0x6de1 && self.peek(0xff86) == 64 {
            self.full_returns += 1;
        }""".replace("FAST_POP", hex(fast_pop))),
            ("    pub fn peek_memory", """    pub fn rts_paused(&self) -> bool {
        self.bus.pio.output_pins()[1].unwrap() & 128 != 0
    }
    pub fn hold_cts(&mut self, hold: bool) {
        self.bus.hold_cts = hold;
    }
    pub fn audit_counts(&self) -> (u64,u64,u64) {
        (self.bus.dequeues, self.bus.uart.lost, self.bus.full_returns)
    }
    pub fn display_pending(&self) -> u8 {
        self.bus.peek(Q_COUNT)
    }
    pub fn peek_memory""".replace("Q_COUNT", hex(q_count))),
        ]),
    ]:
        path = core / name
        source = path.read_text()
        for before, after in edits:
            if source.count(before) != 1:
                raise ValueError(f"Check audit adapter for {before!r}")
            source = source.replace(before, after)
        path.write_text(source)


def stack_probe(core, rom, symbols):
    """Track actual 8085 SP changes, including firmware and interrupt handlers."""
    base = symbols["DIRECT_TOP"]

    def addr(name):
        return symbols["CRT_" + name]

    start = rom.index(b"\x21" + base.to_bytes(2, "little") + b"\xf9",
                      symbols["DIRECT_SESSION"], symbols["START_PROFILE"]) + 3
    restore = b"\x2a" + addr("XSP").to_bytes(2, "little") + b"\xf9"
    restores = [i + 3 for i in range(len(rom)) if rom.startswith(restore, i)]
    sites = dict(START=start, RELEASE=addr("H_RELEASE") + 4,
                 SEEDED=addr("H_SEED_OK"),
                 QUEUE=addr("S_QUEUE"), SAVE_RETURN=addr("S_RETURN") + 13)
    assert all(rom[pc] == 0xf9 for pc in sites.values()) and restores
    assert rom[addr("T_RAM_ENTRY") + 10] == rom[addr("T_RAM_RETURN") + 4] == 0xf9
    phases = """POLL LEAVE TRANSFER BOOK_OPEN B_SCAN M_START T_EDIT H_ENTER H_ENABLE
                S_ENTER S_OPEN PR_PRINT PR_START PET_TOGGLE EDIT_CELLS X_RECEIVE X_TRANSMIT
                K_SELECT Y_SELECT Z_SELECT A_SELECT X_UNWIND""".split()
    lines = [f"const {key}: u16 = {value};" for key, value in dict(
        BASE=base, STACK=symbols["SESSION_STACK"], **sites, FRAME=addr("X_SAVE_STATE"),
        HISTORY=addr("H_START"), TEXT_ENTRY=addr("T_OFFSET_ENTRY") + 10,
        TEXT_RETURN=addr("T_OFFSET_RETURN") + 4).items()]
    lines += [f"const XSP_RESTORES: &[u16] = &{restores};",
              "fn phase(pc: u16) -> Option<&'static str> { match pc {"]
    lines += [f'{addr(name)} => Some("{name}"),' for name in phases]
    (core / "stack_symbols.rs").write_text("\n".join(lines + ["_ => None }}"]))
    shutil.copy(ROOT / "tests/stack.rs", core / "stack.rs")
    path = core / "lib.rs"
    source = path.read_text()
    for old, new in [
        ("pub struct Machine {", "pub struct Machine { probe: stack::Probe,"),
        ("impl Machine {", "mod stack;\nimpl Machine {"),
        ("cpu: Cpu::default(),", "cpu: Cpu::default(), probe: Default::default(),"),
        ("self.cpu.reset();", "self.cpu.reset(); self.probe = Default::default();"),
        ("self.cpu.step(&mut self.bus)", """let option = self.bus.control_latch & 1 != 0;
        let result = self.cpu.step(&mut self.bus)?;
        self.probe.observe(self.bus.instruction_pc, self.cpu.registers().sp,
                           result, option, self.rex_bank(), &self.bus);
        Ok(result)"""),
    ]:
        if source.count(old) != 1:
            raise ValueError(f"Check stack adapter for {old!r}")
        source = source.replace(old, new)
    path.write_text(source)


def stack_report(work, output, symbols):
    import bisect
    import csv
    import re
    names = {}
    for path in ROOT.glob("*.asm"):
        for name in re.findall(r"^(\w+):", path.read_text(), re.M):
            key = name if path.stem in ("startup", "switch", "install", "launcher") else "CRT_" + name
            if key in symbols:
                names[symbols[key]] = name
    addresses = sorted(names)

    def label(pc):
        if pc >= 0x8000 or pc < addresses[0]:
            return f"{pc:04X}"
        start = addresses[bisect.bisect_right(addresses, pc) - 1]
        return f"{names[start]}+{pc-start}"

    # Native TEXT installs its own SP from the system ROM, whose addresses
    # overlap the option ROM. Only resolve option-ROM SPHL sites by name.
    rom = (work / "switcher.rom").read_bytes()
    peaks = {}
    for row in (work / "stack.tsv").read_text().splitlines():
        bank, phase, site, irq, ordinary, top, local, total, sp, pc, option, last, interrupted = row.split("\t")
        site = int(site)
        region = label(site) if site < len(rom) and rom[site] == 0xf9 else f"{site:04X}"
        key = bank, phase, region, irq, ordinary
        for metric, depth in (("local", int(local)), ("total", int(total))):
            if depth > peaks.get((*key, metric), (-1,))[0]:
                peaks[*key, metric] = (depth, local, total, f"{int(top):04X}",
                                       f"{int(sp):04X}", f"{int(pc):04X}", option, label(int(last)), interrupted)
    with output.open("w") as stream:
        writer = csv.writer(stream)
        writer.writerow("bank phase site irq ordinary metric peak local total top sp pc option last_rom irq_bytes".split())
        for key, value in sorted(peaks.items()):
            writer.writerow((*key, *value))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rom", type=Path)
    parser.add_argument("--core", type=Path, default=ROOT.parent / "rust-m100-core")
    parser.add_argument("rex_zip", type=Path)
    parser.add_argument("--original-dvi", type=Path, default=ROOT / "tests/boot.m100dvi.img",
                        help="1983 Gotek boot image for dual-firmware readback tests")
    parser.add_argument("--basic", type=Path, help="Additional tokenized .BA to round-trip")
    audits = parser.add_mutually_exclusive_group()
    audits.add_argument("--paced-4800", action="store_true",
                        help="Run the full suite at 4800 with one idle frame time between incoming bytes")
    audits.add_argument("--paced-9600", action="store_true",
                        help="Run the full suite at 9600 with three idle frame times between incoming bytes")
    audits.add_argument("--flow-audit", action="store_true",
                        help="Compare XON/XOFF at 2400, 4800 and 9600 baud and RTS/CTS at 9600")
    audits.add_argument("--pet-sweep", action="store_true",
                        help="Compare raw and RTS-paced PETSCII at 9600 over eight widths and four start times")
    audits.add_argument("--nano-audit", action="store_true",
                        help="Replay captured GNU nano output in ANSI-BBS and VT100 at 2400, 4800 and 9600")
    audits.add_argument("--ansi-audit", action="store_true",
                        help="Report terminal compatibility at 2400, 4800 and 9600 baud")
    audits.add_argument("--hayes-audit", action="store_true",
                        help="Run 9600-baud Hayes loopback and binary transfer tests")
    audits.add_argument("--screen-audit", type=Path, metavar="DIR",
                        help="Replay pinned BBS screens and art downloaded with screens.py")
    parser.add_argument("--frames", type=Path, metavar="DIR",
                        help="Export native DVI PNGs for screen and PETSCII tests")
    audits.add_argument("--pet-replay", type=Path, metavar="DIR",
                        help="Replay three captured PETSCII responses at 2400, 4800 and 9600 baud")
    audits.add_argument("--pet-live", action="store_true",
                        help="Dial bbs.retrocampus.com:23 with Rust Hayes Telnet at 2400")
    parser.add_argument("--readback-only", action="store_true",
                        help="Require both DVI disks and run just the readback regressions")
    parser.add_argument("--stack-report", type=Path, metavar="CSV",
                        help="Record session stack high-water marks by phase and workspace")
    args = parser.parse_args()
    if args.pet_sweep:
        args.flow_audit = True
    if args.readback_only and any((args.ansi_audit, args.flow_audit, args.nano_audit,
                                   args.screen_audit, args.pet_live, args.pet_replay, args.hayes_audit)):
        parser.error("--readback-only cannot be combined with an audit")
    if args.nano_audit:
        args.ansi_audit = True
    if args.pet_live or args.pet_replay:
        args.hayes_audit = True
    if args.frames and not (args.screen_audit or args.pet_live or args.pet_replay):
        parser.error("--frames requires --screen-audit, --pet-live or --pet-replay")
    if args.screen_audit:
        args.flow_audit = True
    with TemporaryDirectory() as tmp:
        work = Path(tmp)
        if args.pet_sweep:
            (work / "pet-sweep").touch()
        names = ["cpu8085", "tandy-dvi", "model100-core", "model100-session"]
        for name in names:
            shutil.copytree(args.core / "crates" / name, work / name)
        if args.screen_audit:
            import screens
            screens.check_joins((args.core / "roms/dvi/m17.rom").read_bytes())
            screens.prepare(args.screen_audit, work)
        if args.frames:
            (work / "frames").mkdir()
        if args.flow_audit or args.hayes_audit:
            path = work / "tandy-dvi/src/lib.rs"
            src = path.read_text()
            path.write_text(src.replace("    pub fn text(&self)", """    pub fn audit_attributes(&self) -> Vec<u8> {
        self.video_addresses().map(|a| self.board.attributes[a]).collect()
    }
    pub fn text(&self)""", 1))
        if args.pet_replay:
            for i in range(3):
                name = f"pet-retrocampus-23-replay-{i}.bin"
                shutil.copy(args.pet_replay / name, work / name)
        if args.pet_live:
            (work / "retro.live").touch()
        if args.basic:
            shutil.copy(args.basic, work / "fixture.ba")
        if args.paced_4800 or args.paced_9600:
            idle_frames = 1 if args.paced_4800 else 3
            # Preserve the keyboard fixtures' input cadence. Only the temporary
            # peer delays starting another frame. Keep the UART divisor,
            # framing checks, transmit path and guest timing unchanged.
            uart = work / "model100-core/src/uart.rs"
            src = uart.read_text()
            for before, after in [
                ("pub(crate) struct Uart {", "pub(crate) struct Uart {\n    peer_idle: u32,"),
                ("if self.rx_frame.is_none()", """self.peer_idle = self.peer_idle.saturating_sub(u32::from(elapsed));
            if self.peer_idle == 0 && self.rx_frame.is_none()"""),
                ("self.received = frame.byte;", f"""self.peer_idle = {idle_frames} * self.frame(frame.byte, divisor, true).remaining;
                self.received = frame.byte;"""),
            ]:
                if src.count(before) != 1:
                    raise ValueError(f"Check UART fixture for {before}")
                src = src.replace(before, after)
            uart.write_text(src)
        # Return WD write-protect status without accepting sector data.
        floppy = work / "tandy-dvi/src/floppy.rs"
        source = floppy.read_text()
        for old, new in [
            ("struct Floppy {", "struct Floppy { pub protected: [bool; 2],"),
            ("8..=11 => {", """10..=11 if self.protected[drive] => self.status |= 0x40,
            8..=11 => {"""),
        ]:
            if source.count(old) != 1:
                raise ValueError(f"Check floppy adapter for {old!r}")
            source = source.replace(old, new)
        floppy.write_text(source)
        # Count DVI commands at the bus, excluding ordinary display text.
        dvi = work / "tandy-dvi/src/lib.rs"
        source = dvi.read_text()
        for old, new in [
            ("pub struct Dvi {", "pub struct Dvi { pub read_commands: [usize; 2], pub silent_reads: [bool; 2],"),
            ("cpu: Cpu::new(),", "read_commands: [0; 2], silent_reads: [false; 2], cpu: Cpu::new(),"),
            ("pub fn host_write(&mut self, port: u8, value: u8) {", """
    pub fn protect(&mut self, drive: usize) {
        self.board.floppy.protected[drive] = true;
    }
    pub fn host_write(&mut self, port: u8, mut value: u8) {
        if port & 3 == 0 && self.board.link.enabled && self.board.link.mode == 1 {
            // Substitute an unsupported command on the bus so the controller
            // still consumes the request. This also works with packed firmware.
            if let Some(i) = [b'k', b'K'].iter().position(|&cmd| cmd == value) {
                self.read_commands[i] += 1;
                if self.silent_reads[i] {
                    value = 0xff;
                }
            }
        }"""),
        ]:
            if source.count(old) != 1:
                raise ValueError(f"Check DVI adapter for {old!r}")
            source = source.replace(old, new)
        dvi.write_text(source)
        if args.original_dvi.is_file():
            original = args.original_dvi.read_bytes()
            if hashlib.sha256(original).hexdigest() != "ac7aca0d290830d10eb049d40a80ee1a297dfd8d455ba56b98b5f7961d90f081":
                raise ValueError("Expected the original 1983 boot.m100dvi.img")
            (work / "original.img").write_bytes(original)
        elif args.readback_only or args.original_dvi != ROOT / "tests/boot.m100dvi.img":
            parser.error("Missing --original-dvi image")
        instrument(work / "model100-core/src")
        symbols = {}
        switcher = build.image(symbols=symbols)
        audit_counters(work / "model100-core/src", symbols["CRT_FAST_DIRECT_POP"],
                       symbols["CRT_Q_COUNT"])
        if args.stack_report:
            stack_probe(work / "model100-core/src", switcher, symbols)
        printer_fixture(work / "model100-core/src")
        if args.hayes_audit:
            # Use the actual modem synchronously, in a temporary copy only.
            session = work / "model100-session/src"
            for filename, names in [("lib.rs", ["mod modem;"]),
                                    ("modem.rs", ["struct Modem", "fn new(", "fn poll("])]:
                path = session / filename
                source = path.read_text()
                for name in names:
                    before = name if filename == "lib.rs" else "pub(crate) " + name
                    if source.count(before) != 1:
                        raise ValueError(f"Check modem API for {before!r}")
                    source = source.replace(before, "pub " + name)
                path.write_text(source)
        if args.ansi_audit or args.flow_audit or args.hayes_audit:
            import screens
            (work / "cp437.bin").write_bytes(screens.CP437)
            # The full-buffer return at 6DE1h is specific to these system ROMs.
            if args.rom.read_bytes()[0x6ddb:0x6de2] != bytes.fromhex("21 86 ff 7e fe 40 c8"):
                raise ValueError("Unrecognized Model 100 serial ISR")
        (work / "Cargo.toml").write_text("""[workspace]
resolver = "3"
[workspace.package]
version = "0.1.0"
edition = "2024"
[workspace.lints.rust]
unsafe_code = "forbid"
[package]
name = "gtdvi-test"
version.workspace = true
edition.workspace = true
[features]
paced4800 = []
paced9600 = []
audit = []
flow = ["audit"]
hayes = ["audit"]
[dependencies]
cpu8085 = { path = "cpu8085" }
model100-core = { path = "model100-core" }
model100-session = { path = "model100-session" }
""")
        (work / "src").mkdir()
        if args.ansi_audit or args.flow_audit or args.hayes_audit:
            (work / "src/audit").mkdir(exist_ok=True)
            shutil.copy(ROOT / "tests/nano.rs", work / "src/audit/nano.rs")
        if args.nano_audit or args.hayes_audit:
            shutil.copytree(ROOT / "tests/nano", work / "nano")
        shutil.copy(ROOT / "tests/audit.rs", work / "src/audit.rs")
        if args.hayes_audit:
            (work / "src/audit").mkdir(exist_ok=True)
            shutil.copy(ROOT / "tests/retro.rs", work / "src/audit/retro.rs")
            shutil.copy(ROOT / "tests/hayes.rs", work / "src/audit/hayes.rs")
        if args.flow_audit:
            (work / "src/audit").mkdir(exist_ok=True)
            shutil.copy(ROOT / "tests/flow.rs", work / "src/audit/flow.rs")
        shutil.copy(ROOT / "VERSION", work / "VERSION")
        shutil.copy(ROOT / "tests/main.rs", work / "src/main.rs")
        shutil.copy(ROOT / "tests/startup.rs", work / "src/startup.rs")
        shutil.copy(ROOT / "tests/transfer_math.rs", work / "src/transfer_math.rs")
        math_sites = ("XCRC", "Z_WIDE", "X_UPDATE", "K_UPDATE", "Z_UPDATE", "K_DIGITS95",
                      "W_ACCEPT", "W_DATA", "W_LAST", "Y_PHASE", "Y_LEFT", "XNEXT",
                      "Y_TOP", "Y_POWERS", "Y_POWER", "Y_SEND_HEADER")
        (work / "src/transfer_symbols.rs").write_text("".join(
            f"const {name}: u16 = {symbols['CRT_' + name]};\n" for name in math_sites))
        shutil.copy(ROOT / "tests/kermit_peer.py", work / "kermit_peer.py")
        (work / "switcher.rom").write_bytes(switcher)
        (work / "flash.bin").write_bytes(rex_flash(args.rex_zip, switcher))
        subprocess.run(["cargo", "run", "--release", "--quiet", "--offline",
                        *(["--features", "hayes"] if args.hayes_audit else
                          ["--features", "flow"] if args.flow_audit else
                          ["--features", "audit"] if args.ansi_audit else
                          ["--features", "paced4800"] if args.paced_4800 else
                          ["--features", "paced9600"] if args.paced_9600 else []), "--",
                        args.rom.resolve(), args.core.resolve() / "roms/dvi",
                        *(["--readback-only"] if args.readback_only else [])], cwd=work, check=True)
        if args.stack_report:
            stack_report(work, args.stack_report, symbols)
        if args.frames:
            screens.export_frames(work / "frames", args.frames)


if __name__ == "__main__":
    main()
