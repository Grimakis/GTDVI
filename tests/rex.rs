// M100 REX bus fixture. Addresses encode the commands.
// The active bank is a property of the card, independent of the CPU reset.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rex {
    flash: Vec<u8>,
    bank: u8,
    matched: usize,
    state: State,
    disabled: bool,
    program: bool,
}

#[derive(Clone, Debug, Default)]
enum State {
    #[default]
    Idle,
    Command,
    Select,
    Address,
    Data(u16),
    Read,
    Reply(u8),
}

impl Rex {
    fn read(&mut self, address: u16) -> u8 {
        let flash = &mut self.flash;
        const SEQUENCE: [u8; 6] = [184, 242, 52, 176, 49, 191];
        let low = address as u8;
        let data = flash[usize::from(self.bank) * 32768 + usize::from(address)];
        match self.state {
            State::Idle => {
                if low == SEQUENCE[self.matched] {
                    self.matched += 1;
                    if self.matched == SEQUENCE.len() {
                        self.matched = 0;
                        self.state = State::Command;
                    }
                } else {
                    self.matched = 0;
                }
                return data;
            }
            State::Command => match low & 7 {
                0 => self.state = State::Idle,
                1 => self.state = State::Select,
                4 => self.state = State::Read,
                kind @ (3 | 7) => {
                    let selected = if self.disabled { 0 } else { 0x40 };
                    let status = 0x80 | selected | self.bank;
                    let value = if kind == 7 { 0x11 } else { status };
                    self.state = State::Reply(value);
                    return value;
                }
                2 => self.state = State::Data(address),
                // The fixed second unlock byte has no address payload.
                5 => self.state = State::Command,
                6 => self.state = State::Address,
                _ => unreachable!(),
            },
            State::Address => self.state = State::Data(address),
            State::Data(target) => {
                if self.program {
                    flash[usize::from(self.bank) * 32768 + usize::from(target)] &= low;
                    self.program = false;
                } else if low == 0xa0 {
                    self.program = true;
                } else {
                    assert_eq!(low, 0xaa);
                }
                self.state = State::Command;
            }
            State::Select => {
                self.bank = low & 31;
                self.disabled = low & 64 != 0;
                self.state = State::Command;
            }
            State::Read => {
                let value = if self.disabled { 255 } else { data };
                self.state = State::Reply(value);
                return value;
            }
            State::Reply(value) => {
                self.state = State::Command;
                return value;
            }
        }
        low
    }
}

impl crate::Machine {
    pub fn rex_bank(&self) -> u8 {
        self.bus.rex.bank
    }

    pub fn attach_rex(&mut self, flash: Vec<u8>) {
        assert_eq!(flash.len(), 1048576);
        self.bus.rex = Rex {
            flash,
            ..Default::default()
        };
    }

    pub fn fixture_rom(&mut self, rom: crate::RomImage) {
        self.bus.option_rom = Some(rom);
    }

    pub fn profile_defaults(&mut self, offset: usize, defaults: &[u8]) {
        let start = usize::from(self.rex_bank()) * 32768 + offset;
        self.bus.rex.flash[start..start+defaults.len()].copy_from_slice(defaults);
    }

    pub fn reset_card(&mut self) {
        let flash = std::mem::take(&mut self.bus.rex.flash);
        self.attach_rex(flash);
    }
}

impl crate::MachineBus {
    pub(super) fn fetch(&mut self, address: u16) -> u8 {
        if address < 0x8000 && self.control_latch & 1 != 0 && !self.rex.flash.is_empty() {
            return self.rex.read(address);
        }
        self.peek(address)
    }
}
