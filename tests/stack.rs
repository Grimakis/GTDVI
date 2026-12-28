// Compiled only in the temporary test core. Keep the probe on Machine so
// cloning an emulator snapshot also copies the current stack context.
use super::Step;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Write;

include!("stack_symbols.rs");

#[derive(Clone, Copy, Default)]
struct Region {
    top: u16,
    site: u16,
}

#[derive(Clone, Default)]
pub(super) struct Probe {
    region: Region,
    frame: Region,
    save: Region,
    text: Region,
    text_base: u16,
    history_sp: u16,
    phase: &'static str,
    last_rom: u16,
    irq: u16,
    resume_sp: u16,
    low: u16,
}

// Only log improvements. Different workspaces can use the same SPHL at
// different addresses, so retain peaks for both local and total depth.
type Key = (u8, &'static str, u16, u16, bool);
thread_local! {
    static PEAKS: RefCell<HashMap<Key,(u16,u16)>> = RefCell::new(HashMap::new());
}

impl Probe {
    #[inline]
    pub(super) fn observe(
        &mut self,
        pc: u16,
        sp: u16,
        step: Step,
        option: bool,
        bank: u8,
        bus: &super::MachineBus,
    ) {
        if self.region.top == 0 {
            if pc != START || !option || !matches!(step, Step::Executed { opcode: 0xf9 }) {
                return;
            }
            assert_eq!(sp, BASE);
            self.phase = "startup";
            self.region.top = BASE;
        }
        if let Step::Interrupt { vector } = step {
            if self.irq == 0 {
                self.irq = vector;
                self.resume_sp = sp + 2;
                self.low = u16::MAX;
            }
        } else if option && pc < 0x8000 {
            self.last_rom = pc;
            if pc == HISTORY {
                self.history_sp = sp + 2; // H_START's first instruction leaves SP alone
            }
            if pc == FRAME {
                self.frame = self.region;
            }
            if let Some(name) = phase(pc) {
                if self.phase != name {
                    self.phase = name;
                    self.low = u16::MAX;
                }
            }
        }
        if matches!(
            step,
            Step::Executed {
                opcode: 0xf9 | 0x31
            }
        ) {
            // SPHL and LXI SP install a new workspace or restore a saved SP.
            // An XSP rewind retains any saved PF labels.
            let new = Region { top: sp, site: pc };
            self.region = if option && pc < 0x8000 {
                match pc {
                    START | RELEASE => Region {
                        top: BASE,
                        site: START,
                    },
                    SEEDED if sp == self.history_sp => Region {
                        top: BASE,
                        site: START,
                    },
                    QUEUE => {
                        self.save = self.region;
                        new
                    }
                    SAVE_RETURN => self.save,
                    _ if XSP_RESTORES.contains(&pc) => self.frame,
                    _ => new,
                }
            } else if pc >= 0x8000 && pc == sp.wrapping_add(TEXT_ENTRY) {
                self.text = self.region;
                self.text_base = sp;
                new
            } else if self.text_base != 0 && pc == self.text_base + TEXT_RETURN {
                self.text_base = 0;
                self.text
            } else {
                new
            };
            self.low = u16::MAX;
            self.irq = 0;
        }
        if sp > BASE {
            *self = Self::default();
            return;
        }
        if self.irq != 0 && sp >= self.resume_sp {
            self.irq = 0;
            self.low = u16::MAX;
        }
        // Relocated stacks have their own allocation checks. Check the
        // actual BASIC arena boundary as well, even after a file grows.
        if sp < self.region.top.saturating_sub(STACK) {
            panic!(
                "stack overflow in {} at PC={pc:04X}, SP={sp:04X}, top={:04X}, bank={bank}",
                self.phase, self.region.top
            );
        }
        let floor = u16::from_le_bytes([bus.peek(0xfbb6), bus.peek(0xfbb7)]);
        if sp < floor {
            panic!(
                "stack overlaps BASIC in {} at PC={pc:04X}, SP={sp:04X}, floor={floor:04X}, bank={bank}",
                self.phase
            );
        }
        if sp < self.low {
            self.low = sp;
            self.record(bank, pc, sp, option);
        }
    }

    #[cold]
    fn record(&self, bank: u8, pc: u16, sp: u16, option: bool) {
        let interrupted = if self.irq == 0 {
            0
        } else {
            self.resume_sp.saturating_sub(sp)
        };
        let key = (
            bank,
            self.phase,
            self.region.site,
            self.irq,
            self.region.site == START,
        );
        let local = self.region.top.saturating_sub(sp);
        let total = BASE - sp;
        PEAKS.with_borrow_mut(|peaks| {
            let entry = peaks.entry(key).or_default();
            if local > entry.0 || total > entry.1 {
                entry.0 = local.max(entry.0);
                entry.1 = total.max(entry.1);
                let mut file = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open("stack.tsv")
                    .unwrap();
                writeln!(
                    file,
                    "{bank}\t{}\t{}\t{}\t{}\t{}\t{local}\t{total}\t{sp}\t{pc}\t{option}\t{}\t{interrupted}",
                    self.phase, self.region.site, self.irq, self.region.site == START, self.region.top, self.last_rom
                )
                .unwrap();
            }
        });
    }
}
