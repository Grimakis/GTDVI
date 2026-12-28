// Run the assembled transfer routines on the same 8085 as the system tests.
// No interrupts, wait states, UART or disk. Count through RET, excluding CALL.
use cpu8085::{Bus, Cpu, Registers};

include!("transfer_symbols.rs");

struct Memory {
    bytes: [u8; 65536],
    cycles: u64,
}

impl Bus for Memory {
    fn read_opcode(&mut self, addr: u16) -> u8 {
        self.bytes[addr as usize]
    }
    fn read_memory(&mut self, addr: u16) -> u8 {
        self.bytes[addr as usize]
    }
    fn write_memory(&mut self, addr: u16, val: u8) {
        self.bytes[addr as usize] = val;
    }
    fn read_port(&mut self, _: u8) -> u8 {
        unreachable!()
    }
    fn write_port(&mut self, _: u8, _: u8) {
        unreachable!()
    }
    fn advance(&mut self, cycles: u8) {
        self.cycles += u64::from(cycles);
    }
}

impl Memory {
    fn run(&mut self, pc: u16, stop: u16, hl: u16, de: u16, a: u8) -> Registers {
        let [h, l] = hl.to_be_bytes();
        let [d, e] = de.to_be_bytes();
        // Set SP, HL, DE, BC and A through the CPU's ordinary instruction interface.
        self.bytes[0x8000..0x800e].copy_from_slice(&[
            0x31, 0, 0xe0, 0x21, l, h, 0x11, e, d, 0x01, 0x23, 0x55, 0x3e, a,
        ]);
        self.bytes[0xe000..0xe002].fill(0xff);
        let mut cpu = Cpu::default();
        cpu.set_program_counter(0x8000);
        for _ in 0..5 {
            cpu.step(self).unwrap();
        }
        cpu.set_program_counter(pc);
        self.cycles = 0;
        while cpu.registers().pc != stop {
            assert!(self.cycles < 10000, "routine {pc:04x} did not return");
            cpu.step(self).unwrap();
        }
        cpu.registers()
    }

    fn call(&mut self, pc: u16, hl: u16, de: u16, a: u8, total: &mut u64) -> Registers {
        let r = self.run(pc, 0xffff, hl, de, a);
        *total += self.cycles;
        assert_eq!((r.sp, r.b), (0xe002, 0x55));
        r
    }
}

// Enter after sequence and CRC validation. Stop before writing to a device.
// Check both SOH and STX sizes on either side of a 16-bit borrow.
fn ymodem_lengths(m: &mut Memory) {
    let left = Y_LEFT as usize;
    let end = XNEXT as usize;
    let top = Y_TOP as usize;
    for n in [
        0u32, 1, 10, 127, 128, 129, 1023, 1024, 1025, 65535, 65536, 65537, 66559, 66560, 70001,
        9999999, 10000000, 0xffffff,
    ] {
        if n != 0 {
            for size in [128u16, 1024] {
                m.bytes[Y_PHASE as usize] = 2;
                m.bytes[W_LAST as usize] = (size / 128) as u8;
                m.bytes[left..left + 3].copy_from_slice(&n.to_le_bytes()[..3]);
                m.bytes[end..end + 2].copy_from_slice(&(0xc000 + size).to_le_bytes());
                let r = m.run(W_ACCEPT, W_DATA, 0, 0, 0);
                assert_eq!(r.sp, 0xe000);
                let used = n.min(u32::from(size));
                assert_eq!(&m.bytes[left..left + 3], &(n - used).to_le_bytes()[..3]);
                assert_eq!(
                    &m.bytes[end..end + 2],
                    &(0xc000 + used as u16).to_le_bytes()
                );
            }
        }
        // Exercise the outbound header's decimal length independently.
        m.bytes[left..left + 3].copy_from_slice(&n.to_le_bytes()[..3]);
        m.bytes[top..top + 2].copy_from_slice(&0xc000u16.to_le_bytes());
        m.bytes[0xbfff..0xc009].fill(0);
        let r = m.run(Y_POWER, Y_SEND_HEADER, Y_POWERS, 0, 0);
        assert_eq!(r.sp, 0xe000);
        let next = u16::from_le_bytes([m.bytes[top], m.bytes[top + 1]]);
        assert_eq!(&m.bytes[0xc000..next as usize], n.to_string().as_bytes());
    }
}

pub fn check(rom: &[u8]) {
    let mut m = Memory {
        bytes: [0; 65536],
        cycles: 0,
    };
    m.bytes[..rom.len()].copy_from_slice(rom);
    ymodem_lengths(&mut m);
    let (mut x, mut z, mut k, mut digits) = (0, 0, 0, 0);
    // The input is XORed into one byte. Sweep every resulting 16-bit
    // state, varying the actual input byte as well as the initial CRC.
    for state in 0..=u16::MAX {
        let a = (state as u8).wrapping_mul(73).wrapping_add(19);
        let (mut forward, mut reflected) = (state, state);
        for _ in 0..8 {
            forward = (forward << 1) ^ if forward & 0x8000 != 0 { 0x1021 } else { 0 };
            reflected = (reflected >> 1) ^ if reflected & 1 != 0 { 0x8408 } else { 0 };
        }
        m.bytes[XCRC as usize] = 1;
        m.bytes[Z_WIDE as usize] = 0;
        for (pc, total) in [(X_UPDATE, &mut x), (Z_UPDATE, &mut z)] {
            let r = m.call(pc, state ^ (u16::from(a) << 8), 0, a, total);
            assert_eq!(
                (u16::from_be_bytes([r.h, r.l]), r.e, r.c),
                (forward, a, 0x23)
            );
        }
        let r = m.call(K_UPDATE, 0x1234, state ^ u16::from(a), a, &mut k);
        assert_eq!(u16::from_be_bytes([r.d, r.e]), reflected);
        assert_eq!((r.a, r.c, r.h, r.l), (a, a.wrapping_add(0x23), 0x12, 0x34));
    }
    for n in 0..95 * 95 {
        let r = m.call(K_DIGITS95, n, 0x1234, 0, &mut digits);
        assert_eq!((r.h, r.l), ((n / 95) as u8 + 32, (n % 95) as u8 + 32));
        assert_eq!((r.c, r.d, r.e), (0x23, 0x12, 0x34));
    }
    println!(
        "PASS transfer math, mean CRC T-states per byte X/Y {:.1}, Z16 {:.1}, Kermit {:.1}",
        x as f64 / 65536.,
        z as f64 / 65536.,
        k as f64 / 65536.
    );
}
